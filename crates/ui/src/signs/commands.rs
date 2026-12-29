//! Ex sign parsing/completion and list traversals retain the original mutation order.
use super::*;
use reovim_features::ex_command::ExCommand;
use std::ffi::CString;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignExpandTarget {
    State(i32),
    Context(usize),
}

/// Pure Safe Rust classifier for `:sign` command-line completion (`set_context_in_sign_cmd`).
/// Returns `(pattern_offset_in_last, expand_target)`.
fn classify_sign_completion(cmd: i32, begin_byte: u8, last: &[u8]) -> (usize, SignExpandTarget) {
    match last.iter().position(|&b| b == b'=') {
        None => {
            let target = match cmd {
                0 => SignExpandTarget::State(1),
                3 => SignExpandTarget::State(if begin_byte.is_ascii_digit() { 2 } else { 3 }),
                1 | 2 => SignExpandTarget::State(5),
                4 | 5 => SignExpandTarget::State(4),
                _ => SignExpandTarget::Context(1),
            };
            (0, target)
        }
        Some(eq_pos) => {
            let target = match cmd {
                0 => {
                    if last.starts_with(b"texthl")
                        || last.starts_with(b"linehl")
                        || last.starts_with(b"culhl")
                        || last.starts_with(b"numhl")
                    {
                        SignExpandTarget::Context(2)
                    } else if last.starts_with(b"icon") {
                        SignExpandTarget::Context(3)
                    } else {
                        SignExpandTarget::Context(1)
                    }
                }
                3 => {
                    if last.starts_with(b"name") {
                        SignExpandTarget::State(5)
                    } else if last.starts_with(b"group") {
                        SignExpandTarget::State(6)
                    } else if last.starts_with(b"file") {
                        SignExpandTarget::Context(4)
                    } else {
                        SignExpandTarget::Context(1)
                    }
                }
                4 | 5 => {
                    if last.starts_with(b"group") {
                        SignExpandTarget::State(6)
                    } else if last.starts_with(b"file") {
                        SignExpandTarget::Context(4)
                    } else {
                        SignExpandTarget::Context(1)
                    }
                }
                _ => SignExpandTarget::Context(1),
            };
            (eq_pos + 1, target)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignDefineArg {
    Attr { index: usize, value_offset: usize },
    Priority(i32),
}

fn parse_sign_define_arg(arg: &[u8]) -> Option<SignDefineArg> {
    const KEYS: [&[u8]; 6] = [
        b"icon=", b"text=", b"linehl=", b"texthl=", b"culhl=", b"numhl=",
    ];
    if let Some(index) = KEYS.iter().position(|prefix| arg.starts_with(prefix)) {
        return Some(SignDefineArg::Attr {
            index,
            value_offset: KEYS[index].len(),
        });
    }
    arg.strip_prefix(b"priority=")
        .map(|rest| SignDefineArg::Priority(reovim_base::text::atoi(rest)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SignPlaceKey {
    Line,
    Name,
    Group,
    Priority,
    File,
    Buffer,
}

fn parse_sign_place_key(arg: &[u8]) -> Option<(SignPlaceKey, usize)> {
    const PREFIXES: [(&[u8], SignPlaceKey); 6] = [
        (b"line=", SignPlaceKey::Line),
        (b"name=", SignPlaceKey::Name),
        (b"group=", SignPlaceKey::Group),
        (b"priority=", SignPlaceKey::Priority),
        (b"file=", SignPlaceKey::File),
        (b"buffer=", SignPlaceKey::Buffer),
    ];
    PREFIXES
        .iter()
        .find(|(prefix, _)| arg.starts_with(prefix))
        .map(|(prefix, key)| (*key, prefix.len()))
}
pub(crate) fn sign_list_defined(sign: &DefinedSign) {
    let sp = &sign.def;
    show_message(SignMessage::Defined(&sign.name));
    if let Some(icon) = &sign.icon {
        show_message(SignMessage::IconLabel);
        show_message(SignMessage::Translated(icon));
        show_message(SignMessage::NotSupported);
    }
    if sp.text[0] != 0 {
        show_message(SignMessage::TextLabel);
        let mut buffer = [0u8; 64];
        let len = describe_sign_text_into(&mut buffer, &sp.text);
        show_message(SignMessage::Translated(&buffer[..len]));
    }
    if sp.priority > 0 {
        show_message(SignMessage::Priority(sp.priority));
    }
    for (key, id) in [
        (b" linehl=".as_slice(), sp.line),
        (b" texthl=", sp.highlight),
        (b" culhl=", sp.cursorline),
        (b" numhl=", sp.number),
    ] {
        if id > 0 {
            show_message(SignMessage::Plain(key));
            show_message(SignMessage::Plain(&highlight_name(id)));
        }
    }
}

pub(crate) fn sign_list_by_name(name: &CStr) {
    match defined_signs(Some(name.to_bytes())).first() {
        Some(sign) => sign_list_defined(sign),
        None => report_sign_error(SignError::UnknownSign, name),
    }
}

/// Sign marks of `buffer` in namespace `ns` (`u32::MAX`: every namespace), in row order.
fn placed_sign_marks(buffer: BufferRef, ns: i64) -> Vec<crate::marktree::Key> {
    use crate::marktree::iterator::{itr_current, itr_get, itr_next};
    let mut signs = Vec::new();
    with_buf_tree(buffer, |t| {
        let mut itr = crate::marktree::Iter::default();
        itr_get(t, 0, 0, &mut itr);
        while !itr.is_end(t) {
            let mark = itr_current(t, &itr);
            if mark.flags & crate::marktree::END == 0
                && is_sign(mark)
                && (ns == u32::MAX as i64 || ns == mark.namespace as i64)
            {
                signs.push(mark);
            }
            itr_next(t, &mut itr);
        }
    });
    signs.sort_unstable_by(sign_row_cmp);
    signs
}

pub(crate) fn sign_list_placed(requested: Option<BufferRef>, group: Option<&CStr>) {
    let ns = group_get_ns(group);
    show_message(SignMessage::Title);
    // Whatever is shown can wait at the more prompt, where autocommands run: buffers and signs can
    // be gone afterwards. So what a buffer has is taken before anything of it is shown.
    let handles: Vec<i32> = crate::value::window::host::buffers_live_iter()
        .filter(|buf| requested.is_none_or(|requested| buf.raw() == requested))
        .map(|buf| buf.number())
        .collect();
    for handle in handles {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        let mut buffers = crate::value::window::host::buffers_live_iter();
        let Some(buf) = buffers.find(|buf| buf.number() == handle) else {
            continue;
        };
        let buf_ref = buf.raw();
        let placed = |mark| (mark, placed_sign(mark));
        let signs: Vec<_> = match ns {
            ..0 => Vec::new(),
            _ => placed_sign_marks(buf_ref, ns)
                .into_iter()
                .map(placed)
                .collect(),
        };
        if buf_has_signs(buf_ref) {
            let fname = reovim_state::typed_refs::buf::FNAME;
            let name = buf.read_cstr(fname).map(|name| name.to_bytes().to_owned());
            show_message(SignMessage::Newline);
            show_message(SignMessage::BufferHeader(name.as_deref()));
        }
        if signs.is_empty() {
            continue;
        }
        show_message(SignMessage::Newline);
        for (i, (mark, sign)) in signs.iter().enumerate() {
            let group = (mark.namespace != 0).then(|| {
                crate::api::extmark::namespace_name(mark.namespace as i32).unwrap_or_default()
            });
            show_message(SignMessage::Placed {
                name: sign_display_name(sign),
                group: group.as_deref(),
                line: i64::from(mark.pos.row + 1),
                id: mark.id,
                priority: sign.priority as i32,
            });
            if i + 1 < signs.len() {
                show_message(SignMessage::Newline);
            }
        }
    }
}

/// Byte ranges of the `icon=`, `text=`, `linehl=`, `texthl=`, `culhl=` and `numhl=` values
/// and the `priority=` of a `:sign define` attribute list.
#[derive(Debug, Default, PartialEq, Eq)]
struct SignDefineArgs {
    attrs: [Option<(usize, usize)>; 6],
    priority: Option<i32>,
}

/// Pure Safe Rust parser for the `:sign define {name}` attribute list (`sign_define_cmd`).
/// Words end at unescaped white space; on an unknown attribute returns the offset of the
/// rest of the line that nvim reports.
fn parse_sign_define_args(input: &[u8]) -> Result<SignDefineArgs, usize> {
    let mut out = SignDefineArgs::default();
    let mut pos = 0;
    loop {
        pos += input[pos..]
            .iter()
            .position(|&b| !matches!(b, b' ' | b'\t'))
            .unwrap_or(input.len() - pos);
        if pos == input.len() {
            return Ok(out);
        }
        let end = pos + reovim_base::text::skip_escaped_offset(&input[pos..]);
        match parse_sign_define_arg(&input[pos..]) {
            Some(SignDefineArg::Attr {
                index,
                value_offset,
            }) => out.attrs[index] = Some((pos + value_offset, end)),
            Some(SignDefineArg::Priority(p)) => out.priority = Some(p),
            None => return Err(pos),
        }
        if end == input.len() {
            return Ok(out);
        }
        pos = end + 1;
    }
}

/// The NUL-terminated tail of `text` starting at byte `offset`.
fn cstr_tail(text: &CStr, offset: usize) -> &CStr {
    CStr::from_bytes_with_nul(&text.to_bytes_with_nul()[offset..])
        .expect("a CStr suffix holds exactly its terminating NUL")
}

/// An owned C string of `bytes`, a slice of a `CStr` and so free of NUL bytes.
fn owned_cstr(bytes: &[u8]) -> CString {
    CString::new(bytes).expect("a CStr slice holds no NUL byte")
}

pub(crate) fn sign_define_cmd(name: &CStr, line: &CStr) {
    let bytes = line.to_bytes();
    let parsed = match parse_sign_define_args(bytes) {
        Ok(parsed) => parsed,
        Err(offset) => {
            report_sign_error(SignError::InvalidArgument2, cstr_tail(line, offset));
            return;
        }
    };
    let [icon, text, line_hl, highlight, cursorline, number] = parsed
        .attrs
        .map(|range| range.map(|(start, end)| &bytes[start..end]));
    sign_define_by_name(
        name,
        SignDefineAttrs {
            icon,
            text,
            line: line_hl,
            highlight,
            cursorline,
            number,
        },
        parsed.priority.unwrap_or(-1),
    );
}

pub(crate) fn sign_place_cmd(
    buffer: Option<BufferRef>,
    line: i32,
    name: Option<&CStr>,
    id: i32,
    group: Option<&CStr>,
    priority: i32,
) {
    let empty_group = group.is_some_and(|g| g.to_bytes().is_empty());
    if id <= 0 {
        if line >= 0 || name.is_some() || empty_group {
            report_plain_error(SignError::InvalidArgument);
        } else {
            sign_list_placed(buffer, group);
        }
    } else {
        let (Some(name), Some(buffer)) = (name, buffer) else {
            report_plain_error(SignError::InvalidArgument);
            return;
        };
        if empty_group {
            report_plain_error(SignError::InvalidArgument);
            return;
        }
        let mut uid = id as u32;
        sign_place(&mut uid, group, name, buffer, line, priority);
    }
}

pub(crate) fn sign_unplace_cmd(
    mut buffer: Option<BufferRef>,
    mut line: i32,
    name: Option<&CStr>,
    id: i32,
    group: Option<&CStr>,
) {
    if line >= 0 || name.is_some() || group.is_some_and(|g| g.to_bytes().is_empty()) {
        report_plain_error(SignError::InvalidArgument);
        return;
    }
    if id == -1
        && let Some(window) = crate::value::window::host::curwin_live()
    {
        line = window.read(reovim_base::typed_refs::win::CURSOR).line;
        buffer = window.buffer().map(|buffer| buffer.raw());
    }
    if sign_unplace(buffer, id.max(0), group, line) == 0 && line > 0 {
        report_plain_error(SignError::MissingSignNumber);
    }
}

pub(crate) fn sign_jump_cmd(
    buffer: Option<BufferRef>,
    line: i32,
    name: Option<&CStr>,
    id: i32,
    group: Option<&CStr>,
) {
    if name.is_none() && group.is_none() && id == -1 {
        report_plain_error(SignError::ArgumentRequired);
        return;
    }
    let Some(buffer) = buffer else {
        report_plain_error(SignError::InvalidArgument);
        return;
    };
    if group.is_some_and(|g| g.to_bytes().is_empty()) || line >= 0 || name.is_some() {
        report_plain_error(SignError::InvalidArgument);
        return;
    }
    sign_jump(id, group, buffer);
}
/// Returns the byte offset past leading `'0'` digits, keeping at least one byte when all `'0'`.
fn trim_sign_leading_zeros(bytes: &[u8]) -> usize {
    let mut i = 0;
    while i + 1 < bytes.len() && bytes[i] == b'0' {
        i += 1;
    }
    i
}

/// Returns `(word_end, next_non_white)` byte offsets for ASCII space/tab delimited sign tokens.
fn scan_sign_word(bytes: &[u8]) -> (usize, usize) {
    let word_end = bytes
        .iter()
        .position(|&b| matches!(b, b' ' | b'\t'))
        .unwrap_or(bytes.len());
    let mut next = word_end;
    while next < bytes.len() && matches!(bytes[next], b' ' | b'\t') {
        next += 1;
    }
    (word_end, next)
}

#[derive(Debug, PartialEq, Eq)]
enum SignTargetRange {
    None,
    File(usize),
    Buffer {
        nr: i32,
        arg_offset: usize,
        trailing_offset: Option<usize>,
    },
}

#[derive(Debug, PartialEq, Eq)]
struct ParsedSignArgs {
    id: Option<i32>,
    line: Option<i32>,
    priority: Option<i32>,
    name_range: Option<(usize, usize)>,
    group_range: Option<(usize, usize)>,
    target: SignTargetRange,
}

/// Pure Safe Rust parser for `:sign place|unplace|jump` arguments, replacing manual pointer
/// arithmetic and in-place mutation loops in `parse_sign_cmd_args`.
fn parse_sign_place_args(cmd: i32, input: &[u8], initial_id: i32) -> Result<ParsedSignArgs, ()> {
    let mut out = ParsedSignArgs {
        id: None,
        line: None,
        priority: None,
        name_range: None,
        group_range: None,
        target: SignTargetRange::None,
    };
    let mut pos = 0usize;
    let mut cur_id = initial_id;
    if input.first().is_some_and(u8::is_ascii_digit) {
        let (val, consumed) = reovim_base::text::getdigits_i32_bytes(input, true, 0);
        if input
            .get(consumed)
            .is_none_or(|&b| matches!(b, b' ' | b'\t'))
        {
            out.id = Some(val);
            cur_id = val;
            pos = consumed;
            while pos < input.len() && matches!(input[pos], b' ' | b'\t') {
                pos += 1;
            }
        }
    }
    while pos < input.len() {
        let tail = &input[pos..];
        if tail[0] == b'*' && cmd == 4 {
            if cur_id != -1 {
                return Err(());
            }
            out.id = Some(-2);
            cur_id = -2;
            let (_, next) = scan_sign_word(&tail[1..]);
            pos += 1 + next;
            continue;
        }
        let Some((key, prefix_len)) = parse_sign_place_key(tail) else {
            return Err(());
        };
        pos += prefix_len;
        let val_tail = &input[pos..];
        match key {
            SignPlaceKey::Line => {
                out.line = Some(reovim_base::text::atoi(val_tail));
                let (_, next) = scan_sign_word(val_tail);
                pos += next;
            }
            SignPlaceKey::Name => {
                let (word_end, next) = scan_sign_word(val_tail);
                let trimmed = trim_sign_leading_zeros(&val_tail[..word_end]);
                out.name_range = Some((pos + trimmed, pos + word_end));
                pos += next;
            }
            SignPlaceKey::Group => {
                let (word_end, next) = scan_sign_word(val_tail);
                out.group_range = Some((pos, pos + word_end));
                pos += next;
            }
            SignPlaceKey::Priority => {
                out.priority = Some(reovim_base::text::atoi(val_tail));
                let (_, next) = scan_sign_word(val_tail);
                pos += next;
            }
            SignPlaceKey::File => {
                out.target = SignTargetRange::File(pos);
                break;
            }
            SignPlaceKey::Buffer => {
                let (nr, consumed) = reovim_base::text::getdigits_i32_bytes(val_tail, true, 0);
                let after = &val_tail[consumed..];
                let ws_end = after
                    .iter()
                    .position(|&b| !matches!(b, b' ' | b'\t'))
                    .unwrap_or(after.len());
                let trailing_offset = (ws_end < after.len()).then_some(pos + consumed);
                out.target = SignTargetRange::Buffer {
                    nr,
                    arg_offset: pos,
                    trailing_offset,
                };
                break;
            }
        }
    }
    Ok(out)
}

/// Arguments of `:sign place|unplace|jump`, with `-1` for an absent number.
struct SignCmdArgs {
    name: Option<CString>,
    id: i32,
    group: Option<CString>,
    priority: i32,
    buffer: Option<BufferRef>,
    line: i32,
}

/// The buffer of the current window.
fn current_window_buffer() -> Option<BufferRef> {
    crate::value::window::host::curwin_live()
        .and_then(|window| window.buffer())
        .map(|buffer| buffer.raw())
}

/// Resolves the `:sign` arguments in `arg`, reporting errors as nvim does; `None` when the
/// command must not run.
fn parse_sign_cmd_args(cmd: i32, arg: &CStr) -> Option<SignCmdArgs> {
    let input = arg.to_bytes();
    let Ok(parsed) = parse_sign_place_args(cmd, input, -1) else {
        report_plain_error(SignError::InvalidArgument);
        return None;
    };
    let mut out = SignCmdArgs {
        name: parsed
            .name_range
            .map(|(start, end)| owned_cstr(&input[start..end])),
        id: parsed.id.unwrap_or(-1),
        group: parsed
            .group_range
            .map(|(start, end)| owned_cstr(&input[start..end])),
        priority: parsed.priority.unwrap_or(-1),
        buffer: None,
        line: parsed.line.unwrap_or(-1),
    };
    let filename = match parsed.target {
        SignTargetRange::None => None,
        SignTargetRange::File(offset) => {
            let file = cstr_tail(arg, offset);
            out.buffer = value::window::buflist_findname_exp(Some(file)).map(|b| b.raw());
            Some(file)
        }
        SignTargetRange::Buffer {
            nr,
            arg_offset,
            trailing_offset,
        } => {
            out.buffer = BufferRef::from_raw(value::window::reovim_buflist_findnr(nr));
            if let Some(trail) = trailing_offset {
                report_sign_error(SignError::TrailingArgument, cstr_tail(arg, trail));
            }
            Some(cstr_tail(arg, arg_offset))
        }
    };
    match filename {
        Some(file) if out.buffer.is_none() => {
            report_sign_error(SignError::InvalidBufferName, file);
            return None;
        }
        None if (cmd == 3 && parsed.line.is_some()) || cmd == 5 => {
            out.buffer = current_window_buffer();
        }
        _ => {}
    }
    Some(out)
}

pub fn ex_sign(command: &mut ExCommand<'_>) {
    sign_command(command.arg_cstr());
}

/// `:sign {subcommand} ...` over the command argument `arg`.
fn sign_command(arg: &CStr) {
    let bytes = arg.to_bytes();
    let (word_end, rest_start) = scan_sign_word(bytes);
    let index = sign_cmd_idx_bytes(&bytes[..word_end]);
    if index == 6 {
        report_sign_error(SignError::UnknownSignCommand, arg);
        return;
    }
    let rest = cstr_tail(arg, rest_start);
    let rest_bytes = rest.to_bytes();
    if index <= 2 {
        if index == 2 && rest_bytes.is_empty() {
            for sign in defined_signs(None) {
                sign_list_defined(&sign);
            }
        } else if rest_bytes.is_empty() {
            report_plain_error(SignError::MissingSignName);
        } else {
            let (name_end, _) = scan_sign_word(rest_bytes);
            let tail = cstr_tail(rest, (name_end + 1).min(rest_bytes.len()));
            let name_start = trim_sign_leading_zeros(&rest_bytes[..name_end]);
            let name = owned_cstr(&rest_bytes[name_start..name_end]);
            match index {
                0 => sign_define_cmd(&name, tail),
                2 => sign_list_by_name(&name),
                _ => {
                    sign_undefine_by_name(&name);
                }
            }
        }
    } else {
        let Some(args) = parse_sign_cmd_args(index, rest) else {
            return;
        };
        let name = args.name.as_deref();
        let group = args.group.as_deref();
        match index {
            3 => sign_place_cmd(args.buffer, args.line, name, args.id, group, args.priority),
            4 => sign_unplace_cmd(args.buffer, args.line, name, args.id, group),
            5 => sign_jump_cmd(args.buffer, args.line, name, args.id, group),
            _ => {}
        }
    }
}
/// Pure Safe Rust lookup table for static `:sign` completion states (`0..=4`).
fn sign_expand_static_entry(state: i32, index: i32) -> Option<&'static CStr> {
    let table: &[&CStr] = match state {
        0 => &[
            c"define",
            c"undefine",
            c"list",
            c"place",
            c"unplace",
            c"jump",
        ],
        1 => &[
            c"culhl=",
            c"icon=",
            c"linehl=",
            c"numhl=",
            c"text=",
            c"texthl=",
            c"priority=",
        ],
        2 => &[
            c"line=",
            c"name=",
            c"group=",
            c"priority=",
            c"file=",
            c"buffer=",
        ],
        3 | 4 => &[c"group=", c"file=", c"buffer="],
        _ => return None,
    };
    usize::try_from(index)
        .ok()
        .and_then(|i| table.get(i).copied())
}

pub fn get_sign_name(
    _expand: &reovim_base::expand::Expand,
    index: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    match sign_expand_state() {
        state @ 0..=4 => reovim_base::expand::give(sign_expand_static_entry(state, index), take),
        5 => give_nth_sign_name(index, take),
        6 => give_nth_sign_group_name(index, take),
        _ => false,
    }
}

/// Pure Safe Rust scanner for `:sign` command-line completion (`set_context_in_sign_cmd`).
/// Returns `None` when still completing the subcommand word, or `Some((pattern_offset, target))`.
fn resolve_sign_cmd_context(arg: &[u8]) -> Option<(usize, SignExpandTarget)> {
    let skip_white = |mut i: usize| {
        while i < arg.len() && matches!(arg[i], b' ' | b'\t') {
            i += 1;
        }
        i
    };
    let end_word = |mut i: usize| {
        while i < arg.len() && !matches!(arg[i], b' ' | b'\t') {
            i += 1;
        }
        i
    };
    let end = end_word(0);
    if end == arg.len() {
        return None;
    }
    let cmd = sign_cmd_idx_bytes(&arg[..end]);
    let begin = skip_white(end);
    let begin_byte = arg.get(begin).copied().unwrap_or(0);
    let mut p = begin;
    let mut last;
    loop {
        p = skip_white(p);
        last = p;
        p = end_word(p);
        if p == arg.len() {
            break;
        }
    }
    let (pattern_offset, target) = classify_sign_completion(cmd, begin_byte, &arg[last..]);
    Some((last + pattern_offset, target))
}

/// Sets what the argument of `:sign` completes to.
pub fn set_context_in_sign_cmd(xp: &reovim_base::expand::Expand, argument: &CStr) {
    let contexts = host_expand_contexts();
    set_sign_expand_state(0);
    xp.complete(contexts[0], argument, 0);
    if let Some((pattern_offset, target)) = resolve_sign_cmd_context(argument.to_bytes()) {
        xp.set_pattern(argument, pattern_offset);
        match target {
            SignExpandTarget::State(state) => set_sign_expand_state(state),
            SignExpandTarget::Context(index) => xp.context.set(contexts[index]),
        }
    }
}

#[cfg(test)]
mod signs_commands_safe_tests {
    use super::{
        SignExpandTarget, classify_sign_completion, resolve_sign_cmd_context,
        set_context_in_sign_cmd, sign_expand_state,
    };

    #[test]
    fn set_context_in_sign_cmd_completes_the_last_argument() {
        let xp = reovim_base::expand::Expand::empty();
        let argument = c"define foo texthl=Error";
        set_context_in_sign_cmd(&xp, argument);
        assert_eq!(xp.context.get(), reovim_base::expand::HIGHLIGHT);
        assert_eq!(xp.pattern().unwrap().to_bytes(), &argument.to_bytes()[18..]);

        let argument = c"place 1 line=2 name=bar";
        xp.begin(argument.to_bytes(), argument.count_bytes());
        set_context_in_sign_cmd(&xp, argument);
        assert_eq!(xp.context.get(), reovim_base::expand::SIGN);
        assert_eq!(sign_expand_state(), 5);
        assert_eq!(xp.pattern().unwrap().to_bytes(), &argument.to_bytes()[20..]);
    }

    #[test]
    fn resolve_sign_cmd_context_splits_command_and_last_argument() {
        assert_eq!(resolve_sign_cmd_context(b""), None);
        assert_eq!(resolve_sign_cmd_context(b"define"), None);
        assert_eq!(
            resolve_sign_cmd_context(b"define foo texthl=Error"),
            Some((18, SignExpandTarget::Context(2)))
        );
        assert_eq!(
            resolve_sign_cmd_context(b"place 1 line=2 name=bar"),
            Some((20, SignExpandTarget::State(5)))
        );
        assert_eq!(
            resolve_sign_cmd_context(b"place "),
            Some((6, SignExpandTarget::State(3)))
        );
    }

    #[test]
    fn classify_sign_completion_covers_define_place_and_unplace() {
        assert_eq!(
            classify_sign_completion(0, b'x', b"texthl=Error"),
            (7, SignExpandTarget::Context(2))
        );
        assert_eq!(
            classify_sign_completion(0, b'x', b"icon=foo"),
            (5, SignExpandTarget::Context(3))
        );
        assert_eq!(
            classify_sign_completion(0, b'x', b"other=1"),
            (6, SignExpandTarget::Context(1))
        );
        assert_eq!(
            classify_sign_completion(0, b'x', b"mySign"),
            (0, SignExpandTarget::State(1))
        );
        assert_eq!(
            classify_sign_completion(3, b'1', b"name=foo"),
            (5, SignExpandTarget::State(5))
        );
        assert_eq!(
            classify_sign_completion(3, b'1', b"group=g"),
            (6, SignExpandTarget::State(6))
        );
        assert_eq!(
            classify_sign_completion(3, b'1', b"file=a.rs"),
            (5, SignExpandTarget::Context(4))
        );
        assert_eq!(
            classify_sign_completion(3, b'1', b"123"),
            (0, SignExpandTarget::State(2))
        );
        assert_eq!(
            classify_sign_completion(3, b'a', b"abc"),
            (0, SignExpandTarget::State(3))
        );
        assert_eq!(
            classify_sign_completion(4, b'a', b"group=g"),
            (6, SignExpandTarget::State(6))
        );
        assert_eq!(
            classify_sign_completion(5, b'a', b"file=x"),
            (5, SignExpandTarget::Context(4))
        );
    }

    #[test]
    fn sign_expand_static_entry_bounds_and_tables() {
        assert_eq!(super::sign_expand_static_entry(0, 0), Some(c"define"));
        assert_eq!(super::sign_expand_static_entry(0, 5), Some(c"jump"));
        assert_eq!(super::sign_expand_static_entry(0, 6), None);
        assert_eq!(super::sign_expand_static_entry(0, -1), None);
        assert_eq!(super::sign_expand_static_entry(1, 6), Some(c"priority="));
        assert_eq!(super::sign_expand_static_entry(2, 0), Some(c"line="));
        assert_eq!(super::sign_expand_static_entry(3, 2), Some(c"buffer="));
        assert_eq!(super::sign_expand_static_entry(4, 2), Some(c"buffer="));
        assert_eq!(super::sign_expand_static_entry(99, 0), None);
    }

    #[test]
    fn parse_sign_place_args_handles_id_star_keys_leading_zeros_and_targets() {
        assert_eq!(super::trim_sign_leading_zeros(b"00042"), 3);
        assert_eq!(super::trim_sign_leading_zeros(b"000"), 2);
        assert_eq!(super::trim_sign_leading_zeros(b"abc"), 0);

        let parsed = super::parse_sign_place_args(
            3,
            b"12 line=5 name=007 group=g1 priority=20 file=a.rs",
            -1,
        )
        .expect("valid place args");
        assert_eq!(parsed.id, Some(12));
        assert_eq!(parsed.line, Some(5));
        assert_eq!(parsed.name_range, Some((17, 18))); // "7"
        assert_eq!(parsed.group_range, Some((25, 27))); // "g1"
        assert_eq!(parsed.priority, Some(20));
        assert_eq!(parsed.target, super::SignTargetRange::File(45));

        let unplace_all =
            super::parse_sign_place_args(4, b"* buffer=3 extra", -1).expect("valid unplace *");
        assert_eq!(unplace_all.id, Some(-2));
        assert_eq!(
            unplace_all.target,
            super::SignTargetRange::Buffer {
                nr: 3,
                arg_offset: 9,
                trailing_offset: Some(10),
            }
        );

        // `*` after explicit id fails.
        assert!(super::parse_sign_place_args(4, b"5 *", -1).is_err());
        // `*` only allowed for unplace (cmd=4).
        assert!(super::parse_sign_place_args(3, b"*", -1).is_err());
        // Unknown key fails.
        assert!(super::parse_sign_place_args(3, b"bogus=1", -1).is_err());
    }

    #[test]
    fn parse_sign_define_args_splits_escaped_words_and_reports_rest() {
        let input: &[u8] = br"  text=>> texthl=Err\ or icon=a\ b.png  priority=12x linehl=L";
        let parsed = super::parse_sign_define_args(input).expect("valid define args");
        let value = |i: usize| parsed.attrs[i].map(|(start, end)| &input[start..end]);
        assert_eq!(value(0), Some(&br"a\ b.png"[..]));
        assert_eq!(value(1), Some(&b">>"[..]));
        assert_eq!(value(2), Some(&b"L"[..]));
        assert_eq!(value(3), Some(&br"Err\ or"[..]));
        assert_eq!(value(4), None);
        assert_eq!(value(5), None);
        assert_eq!(parsed.priority, Some(12));
        assert_eq!(
            super::parse_sign_define_args(b"text=a text=b").map(|p| p.attrs[1]),
            Ok(Some((12, 13)))
        );
        assert_eq!(
            super::parse_sign_define_args(b""),
            Ok(super::SignDefineArgs::default())
        );
        assert_eq!(
            super::parse_sign_define_args(b"text=x bogus=1 numhl=N"),
            Err(7)
        );
    }

    #[test]
    fn cstr_tail_keeps_the_terminating_nul() {
        assert_eq!(super::cstr_tail(c"abc def", 4), c"def");
        assert_eq!(super::cstr_tail(c"abc", 3), c"");
    }
}
