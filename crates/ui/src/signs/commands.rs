//! Ex sign parsing/completion and list traversals retain the original mutation order.
use super::*;
use crate::api::command::parse_c_atoi;
use crate::{
    text::{reovim_text_skiptowhite as end_word, reovim_text_skipwhite as white},
    value::abi_types::Exarg,
};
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
        .map(|rest| SignDefineArg::Priority(parse_c_atoi(rest)))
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
unsafe fn message(code: i32, text: *const u8) {
    // SAFETY: Caller passes null or a valid NUL-terminated C string for message code `code`.
    unsafe { show_message(code, text, ptr::null(), 0, 0, 0) }
}

pub(crate) fn sign_list_defined(sp: &Definition) {
    // SAFETY: `sp` is a live `Definition` with valid NUL-terminated `name`/`icon` on the main thread.
    unsafe {
        message(4, sp.name);
        if !sp.icon.is_null() {
            message(5, ptr::null());
            message(6, sp.icon);
            message(7, ptr::null());
        }
        if sp.text[0] != 0 {
            message(8, ptr::null());
            let mut buffer = [0u8; 64];
            describe_sign_text_into(&mut buffer, &sp.text);
            message(6, buffer.as_ptr());
        }
        if sp.priority > 0 {
            show_message(9, ptr::null(), ptr::null(), 0, 0, sp.priority);
        }
        for (key, id) in [
            (c" linehl=", sp.line),
            (c" texthl=", sp.highlight),
            (c" culhl=", sp.cursorline),
            (c" numhl=", sp.number),
        ] {
            if id > 0 {
                message(10, key.as_ptr().cast());
                let name =
                    highlight_group::reovim_get_highlight_name_ext(ptr::null_mut(), id - 1, false);
                message(
                    10,
                    if name.is_null() {
                        c"NONE".as_ptr().cast()
                    } else {
                        name
                    },
                );
            }
        }
    }
}

pub(crate) fn sign_list_by_name(name: &CStr) {
    let sp = lookup_bytes(name.to_bytes());
    if !sp.is_null() {
        // SAFETY: `sp` points to a pinned `OwnedSignDef::def` alive in `SIGN_DEFINITIONS`.
        sign_list_defined(unsafe { &*sp });
    } else {
        report_sign_error(SignError::UnknownSign, name);
    }
}

pub(crate) fn sign_list_placed(requested: Option<BufferRef>, group: Option<&CStr>) {
    use crate::marktree::iterator::*;
    // SAFETY: `requested` (if `Some`) and `firstbuf` buffers are live main-thread buffers with marktrees.
    unsafe {
        let mut buffer = match requested {
            Some(buf) => buf.as_ptr(),
            None => *host_first_buffer(),
        };
        let ns = group_get_ns(group);
        message(0, ptr::null());
        while let Some(buf_ref) = BufferRef::from_raw(buffer)
            && !*crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>()
        {
            if buf_has_signs(buf_ref) {
                message(1, ptr::null());
                let name = *buffer
                    .cast::<u8>()
                    .add(super::BUFFER_NAME)
                    .cast::<*const u8>();
                message(2, name);
            }
            if ns >= 0 {
                let mut signs: Vec<crate::marktree::Key> = Vec::new();
                let mut itr = crate::marktree::Iter::default();
                let t = tree(buf_ref);
                marktree_itr_get(t, 0, 0, &mut itr);
                while !itr.node.is_null() {
                    let mark = marktree_itr_current(&itr);
                    if mark.flags & crate::marktree::END == 0
                        && is_sign(mark)
                        && (ns == u32::MAX as i64 || ns == mark.namespace as i64)
                    {
                        signs.push(mark);
                    }
                    marktree_itr_next(t, &mut itr);
                }
                if !signs.is_empty() {
                    signs.sort_unstable_by(sign_row_cmp);
                    message(1, ptr::null());
                    for (i, mark) in signs.iter().enumerate() {
                        let sign = &*crate::decoration::reovim_decor_find_sign(mark_decor(*mark));
                        let name = if sign.sign_name.is_null() {
                            ptr::null()
                        } else {
                            sign_get_name(sign)
                        };
                        let group = if mark.namespace == 0 {
                            ptr::null()
                        } else {
                            crate::api::extmark::describe(
                                mark.namespace as i32,
                                c"".as_ptr().cast(),
                            )
                        };
                        show_message(
                            3,
                            name,
                            group,
                            (mark.pos.row + 1) as i64,
                            mark.id,
                            sign.priority as i32,
                        );
                        if i + 1 < signs.len() {
                            message(1, ptr::null());
                        }
                    }
                }
            }
            if requested.is_some() {
                return;
            }
            buffer = *buffer
                .cast::<u8>()
                .add(super::BUFFER_NEXT)
                .cast::<*mut c_void>();
        }
    }
}

/// # Safety
/// `line` must be a writable NUL-terminated command argument string on the main thread.
pub(crate) unsafe fn sign_define_cmd(name: &CStr, mut line: *mut u8) {
    // SAFETY: Caller passes writable NUL-terminated `line`; parsed slices stay within `line`.
    unsafe {
        let mut attrs = [ptr::null_mut(); 6];
        let mut priority = -1;
        loop {
            let arg = white(line);
            if *arg == 0 {
                break;
            }
            line = crate::text::reovim_text_skip_escaped(arg);
            let arg_cstr = CStr::from_ptr(arg.cast());
            match parse_sign_define_arg(arg_cstr.to_bytes()) {
                Some(SignDefineArg::Attr {
                    index,
                    value_offset,
                }) => {
                    attrs[index] = arg.add(value_offset);
                }
                Some(SignDefineArg::Priority(p)) => {
                    priority = p;
                }
                None => {
                    report_sign_error(SignError::InvalidArgument2, arg_cstr);
                    return;
                }
            }
            if *line == 0 {
                break;
            }
            *line = 0;
            line = line.add(1);
        }
        let opt_bytes = |p: *mut u8| (!p.is_null()).then(|| CStr::from_ptr(p.cast()).to_bytes());
        sign_define_by_name(
            name,
            SignDefineAttrs {
                icon: opt_bytes(attrs[0]),
                text: opt_bytes(attrs[1]),
                line: opt_bytes(attrs[2]),
                highlight: opt_bytes(attrs[3]),
                cursorline: opt_bytes(attrs[4]),
                number: opt_bytes(attrs[5]),
            },
            priority,
        );
    }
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
    if id == -1 {
        // SAFETY: `curwin` is a live window with valid cursor and `w_buffer` on the main thread.
        unsafe {
            let w = *crate::value::window::host::current_win();
            line = (*w
                .cast::<u8>()
                .add(crate::value::window::host::win_cursor())
                .cast::<value::mbyte::Position>())
            .line;
            let raw_buf = *w
                .cast::<u8>()
                .add(crate::value::window::WIN_BUFFER)
                .cast::<*mut c_void>();
            buffer = BufferRef::from_raw(raw_buf);
        }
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
                out.line = Some(parse_c_atoi(val_tail));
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
                out.priority = Some(parse_c_atoi(val_tail));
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

/// # Safety
/// `arg` must be a writable NUL-terminated `:sign` argument buffer on the main thread.
pub(crate) unsafe fn parse_sign_cmd_args(
    cmd: i32,
    arg: *mut u8,
    name: &mut *mut u8,
    id: &mut i32,
    group: &mut *mut u8,
    priority: &mut i32,
    buffer: &mut Option<BufferRef>,
    line: &mut i32,
) -> bool {
    // SAFETY: Caller guarantees `arg` is a writable NUL-terminated buffer on the main editor thread.
    unsafe {
        let input = CStr::from_ptr(arg.cast()).to_bytes();
        let input_len = input.len();
        let Ok(parsed) = parse_sign_place_args(cmd, input, *id) else {
            report_plain_error(SignError::InvalidArgument);
            return false;
        };
        if let Some(v) = parsed.id {
            *id = v;
        }
        if let Some(v) = parsed.line {
            *line = v;
        }
        if let Some(v) = parsed.priority {
            *priority = v;
        }
        if let Some((start, end)) = parsed.name_range {
            if end < input_len {
                *arg.add(end) = 0;
            }
            *name = arg.add(start);
        }
        if let Some((start, end)) = parsed.group_range {
            if end < input_len {
                *arg.add(end) = 0;
            }
            *group = arg.add(start);
        }
        let filename = match parsed.target {
            SignTargetRange::None => ptr::null_mut(),
            SignTargetRange::File(off) => {
                let f = arg.add(off);
                *buffer = BufferRef::from_raw(value::window::reovim_buflist_findname_exp(f));
                f
            }
            SignTargetRange::Buffer {
                nr,
                arg_offset,
                trailing_offset,
            } => {
                let f = arg.add(arg_offset);
                *buffer = BufferRef::from_raw(value::window::reovim_buflist_findnr(nr));
                if let Some(trail) = trailing_offset {
                    report_sign_error(
                        SignError::TrailingArgument,
                        CStr::from_ptr(arg.add(trail).cast()),
                    );
                }
                f
            }
        };
        if !filename.is_null() && buffer.is_none() {
            report_sign_error(
                SignError::InvalidBufferName,
                CStr::from_ptr(filename.cast()),
            );
            return false;
        }
        if filename.is_null() && ((cmd == 3 && parsed.line.is_some()) || cmd == 5) {
            let w = *crate::value::window::host::current_win();
            *buffer = BufferRef::from_raw(
                *w.cast::<u8>()
                    .add(crate::value::window::WIN_BUFFER)
                    .cast::<*mut c_void>(),
            );
        }
        true
    }
}

pub(crate) fn ex_sign(ex: &mut Exarg) {
    // SAFETY: `ex` is a live `Exarg` with a writable NUL-terminated `arg` string on the main thread.
    unsafe {
        let mut arg = ex.arg;
        let p = end_word(arg);
        let len = p.offset_from(arg).max(0) as usize;
        let index = sign_cmd_idx_bytes(core::slice::from_raw_parts(arg, len));
        if index == 6 {
            report_sign_error(SignError::UnknownSignCommand, CStr::from_ptr(arg.cast()));
            return;
        }
        arg = white(p);
        if index <= 2 {
            if index == 2 && *arg == 0 {
                for sp in all_sign_definitions() {
                    sign_list_defined(&*sp);
                }
            } else if *arg == 0 {
                report_plain_error(SignError::MissingSignName);
            } else {
                let arg_bytes = CStr::from_ptr(arg.cast()).to_bytes();
                let (word_end, _) = scan_sign_word(arg_bytes);
                let tail_ptr = if word_end < arg_bytes.len() {
                    *arg.add(word_end) = 0;
                    arg.add(word_end + 1)
                } else {
                    arg.add(word_end)
                };
                let trimmed = trim_sign_leading_zeros(&arg_bytes[..word_end]);
                arg = arg.add(trimmed);
                let name_cstr = CStr::from_ptr(arg.cast());
                match index {
                    0 => sign_define_cmd(name_cstr, tail_ptr),
                    2 => sign_list_by_name(name_cstr),
                    _ => {
                        sign_undefine_by_name(name_cstr);
                    }
                }
            }
        } else {
            let mut id = -1;
            let mut line = -1;
            let mut name = ptr::null_mut();
            let mut group = ptr::null_mut();
            let mut priority = -1;
            let mut buffer = None;
            if !parse_sign_cmd_args(
                index,
                arg,
                &mut name,
                &mut id,
                &mut group,
                &mut priority,
                &mut buffer,
                &mut line,
            ) {
                return;
            }
            let name_cstr = (!name.is_null()).then(|| CStr::from_ptr(name.cast()));
            let group_cstr = (!group.is_null()).then(|| CStr::from_ptr(group.cast()));
            match index {
                3 => sign_place_cmd(buffer, line, name_cstr, id, group_cstr, priority),
                4 => sign_unplace_cmd(buffer, line, name_cstr, id, group_cstr),
                5 => sign_jump_cmd(buffer, line, name_cstr, id, group_cstr),
                _ => {}
            }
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

pub fn get_sign_name(_expand: *mut c_void, index: i32) -> *mut u8 {
    match sign_expand_state() {
        state @ 0..=4 => sign_expand_static_entry(state, index)
            .map_or(ptr::null_mut(), |s| s.as_ptr().cast_mut().cast()),
        5 => get_nth_sign_name(index),
        6 => get_nth_sign_group_name(index),
        _ => ptr::null_mut(),
    }
}

/// # Safety
/// Arguments retain the corresponding Native sign controller contract.
pub unsafe extern "C" fn set_context_in_sign_cmd(expand: *mut c_void, arg: *mut u8) {
    // SAFETY: Caller passes valid `expand_T` and NUL-terminated `arg` on the main editor thread.
    unsafe {
        let context = expand
            .cast::<u8>()
            .add(host_expand_offsets()[0])
            .cast::<i32>();
        let pattern = expand
            .cast::<u8>()
            .add(host_expand_offsets()[1])
            .cast::<*mut u8>();
        *context = host_expand_contexts()[0];
        set_sign_expand_state(0);
        *pattern = arg;
        let end = end_word(arg);
        if *end == 0 {
            return;
        }
        let len = end.offset_from(arg).max(0) as usize;
        let cmd = sign_cmd_idx_bytes(core::slice::from_raw_parts(arg, len));
        let begin = white(end);
        let mut p = begin;
        let mut last;
        loop {
            p = white(p);
            last = p;
            p = end_word(p);
            if *p == 0 {
                break;
            }
        }
        let last_bytes = CStr::from_ptr(last.cast()).to_bytes();
        let (pattern_offset, target) = classify_sign_completion(cmd, *begin, last_bytes);
        *pattern = last.add(pattern_offset);
        match target {
            SignExpandTarget::State(state) => set_sign_expand_state(state),
            SignExpandTarget::Context(idx) => *context = host_expand_contexts()[idx],
        }
    }
}

#[cfg(test)]
mod signs_commands_safe_tests {
    use super::{SignExpandTarget, classify_sign_completion};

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
}
