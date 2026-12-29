//! Active iterator and callback payloads preserve vector reallocation and oneshot ordering.
use super::{
    registration::{ActiveBuffer, FastPatternKind},
    registry::{self, Handler, HeldCallback, Pattern, PatternKind},
};
use crate::value::execution_stack::{self, Name};
use crate::{
    script::api_object::{ApiData, ApiDict, ApiObject, ApiPair, ApiString},
    value::Value,
};
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
    ptr,
};
use reovim_base::autocmd_event::AutoEvent;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::{
    editor_globals::SharedCStr,
    line_source::{LineSource, SourceKind, SourceLine},
    typed_refs::LiveBuffer,
};
use std::rc::Rc;
fn borrowed(text: Option<&CStr>) -> ApiString {
    match text {
        None => ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
        Some(s) => ApiString {
            data: s.as_ptr().cast_mut().cast(),
            size: s.to_bytes().len(),
        },
    }
}
/// Pure Safe Rust lookup of the static event name bytes for `event`.
pub(crate) fn event_name_bytes(event: i32) -> &'static [u8] {
    if (0..super::COUNT).contains(&event) {
        super::retired::event_name_bytes(event as usize)
    } else {
        b"Unknown"
    }
}

fn event_string(event: i32) -> ApiString {
    if (0..super::COUNT).contains(&event) {
        let name = super::retired::EVENT_NAME_TEXT[event as usize];
        ApiString {
            data: name.as_ptr().cast_mut().cast(),
            size: name.count_bytes(),
        }
    } else {
        ApiString {
            data: c"Unknown".as_ptr().cast_mut().cast(),
            size: 7,
        }
    }
}

/// Formats a printf-style template with two `%s` arguments (plus `%%` escaping)
/// into `out`, NUL-terminating and truncating at `out.len() - 1` if needed.
/// Returns the number of non-NUL bytes written.
pub(crate) fn format_two_str_template(
    template: &[u8],
    first: &[u8],
    second: &[u8],
    out: &mut [u8],
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let mut len = 0usize;
    let mut push = |bytes: &[u8]| {
        let n = bytes.len().min(cap - len);
        out[len..len + n].copy_from_slice(&bytes[..n]);
        len += n;
    };
    let mut arg_idx = 0u8;
    let mut i = 0;
    while i < template.len() {
        if template[i] == b'%' && i + 1 < template.len() {
            match template[i + 1] {
                b's' => {
                    let arg = match arg_idx {
                        0 => first,
                        1 => second,
                        _ => b"",
                    };
                    arg_idx = arg_idx.saturating_add(1);
                    push(arg);
                    i += 2;
                    continue;
                }
                b'%' => {
                    push(b"%");
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        push(&template[i..i + 1]);
        i += 1;
    }
    out[len] = 0;
    len
}

/// Pure Safe Rust fast ASCII pattern matching for simple autocmd patterns
/// (`*`, literal, `*suffix`, `prefix*`).
/// Returns `Some(matched)` when provably equivalent to the regex engine,
/// or `None` when the caller must fall back to regex matching.
#[inline]
pub(crate) fn match_fast_pattern(
    kind: FastPatternKind,
    pat_bytes: &[u8],
    tail_bytes: &[u8],
    ignore_case: bool,
) -> Option<bool> {
    if !tail_bytes.is_ascii() || tail_bytes.contains(&b'\n') {
        return None;
    }
    Some(match kind {
        FastPatternKind::Any => true,
        FastPatternKind::Literal => {
            if ignore_case {
                tail_bytes.eq_ignore_ascii_case(pat_bytes)
            } else {
                tail_bytes == pat_bytes
            }
        }
        FastPatternKind::Suffix => {
            let s = &pat_bytes[1..];
            tail_bytes.len() >= s.len()
                && if ignore_case {
                    tail_bytes[tail_bytes.len() - s.len()..].eq_ignore_ascii_case(s)
                } else {
                    &tail_bytes[tail_bytes.len() - s.len()..] == s
                }
        }
        FastPatternKind::Prefix => {
            let p = &pat_bytes[..pat_bytes.len() - 1];
            tail_bytes.len() >= p.len()
                && if ignore_case {
                    tail_bytes[..p.len()].eq_ignore_ascii_case(p)
                } else {
                    &tail_bytes[..p.len()] == p
                }
        }
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CallbackGroupAction {
    Abort,
    Omit,
    Include(i64),
}

#[inline]
pub(crate) fn callback_group_action(group: i32) -> CallbackGroupAction {
    match group {
        -2 => CallbackGroupAction::Abort,
        -1 | -3 | -4 => CallbackGroupAction::Omit,
        g => CallbackGroupAction::Include(i64::from(g)),
    }
}
/// An event whose autocommands run, and how far that is. It is what their commands are read from.
pub(super) struct ActiveCommand<'a> {
    /// The pattern of the command that runs, or ran last.
    pub(super) last_pattern: RefCell<Option<Rc<Pattern>>>,
    /// The place in the table of the command that is next.
    pub(super) index: Cell<usize>,
    /// How many commands the event had when it began: later ones do not run.
    pub(super) size: usize,
    pub(super) original_file: Option<SharedCStr>,
    pub(super) filename: SharedCStr,
    pub(super) shortname: Option<SharedCStr>,
    /// Where the last part of `filename` begins.
    pub(super) tail: usize,
    pub(super) group: i32,
    pub(super) event: i32,
    pub(super) buffer: ActiveBuffer,
    pub(super) data: Option<&'a ApiObject>,
}
fn integer(value: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: value },
    }
}
fn string(text: Option<&CStr>) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: borrowed(text),
        },
    }
}
/// Whether `pat` matches by comparing bytes; `None` when only its program can tell.
fn match_without_program(pat: &Pattern, tail: &CStr, ignore_case: bool) -> Option<bool> {
    match pat.kind {
        PatternKind::Fast(kind) => {
            match_fast_pattern(kind, pat.text.as_bytes(), tail.to_bytes(), ignore_case)
        }
        PatternKind::Tail | PatternKind::WholePath => None,
    }
}

/// Whether the program of `pat` matches; it is compiled here when a fast pattern needs it.
fn match_program(
    pat: &Pattern,
    fname: &CStr,
    short: Option<&CStr>,
    tail: &CStr,
    ignore_case: bool,
) -> bool {
    let held = pat.regex.borrow().clone();
    let program = match pat.kind {
        PatternKind::Fast(_) => held.or_else(|| {
            super::registration::intern_or_compile_regex(pat.text.as_bytes())
                .map(|(regex, _)| regex)
        }),
        PatternKind::Tail | PatternKind::WholePath => held,
    };
    let Some(mut regex) = program else {
        return false;
    };
    super::registration::REGEX_EXECS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let matched = if pat.kind == PatternKind::WholePath {
        regex.is_match(fname, ignore_case)
            || short.is_some_and(|short| regex.is_match(short, ignore_case))
    } else {
        regex.is_match(tail, ignore_case)
    };
    // The program that execution leaves is the one kept.
    let previous = pat.regex.replace(Some(regex));
    drop(previous);
    matched
}

/// Estack names formatted for matched patterns (RS-127 test hook).
pub(crate) static NAME_BUILDS: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);

/// What the execution stack shows while a command of `pat` runs for `event`.
fn stack_name(pat: &Pattern, event: i32) -> Rc<CStr> {
    let name = pat.name.get_or_init(|| {
        let name_bytes = event_name_bytes(event);
        let format = super::retired::reovim_autocmd_translate(c"%s Autocommands for \"%s\"");
        let size = format.count_bytes() + name_bytes.len() + pat.text.count_bytes() + 1;
        let mut buf = vec![0u8; size];
        let written =
            format_two_str_template(format.to_bytes(), name_bytes, pat.text.as_bytes(), &mut buf);
        NAME_BUILDS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        CStr::from_bytes_until_nul(&buf[..=written])
            .unwrap_or_default()
            .into()
    });
    Rc::clone(name)
}

/// A command that may be the next one, with its place.
enum Candidate {
    /// It has the pattern of the one before.
    SamePattern(usize),
    Matches(usize, Rc<Pattern>),
    /// The program of the pattern must tell.
    Unsure(usize, Rc<Pattern>),
}

/// nvim's `aucmd_next()`: goes to the next command that is for this event. `last_pattern` is `None`
/// when there is none.
pub(super) fn next(apc: &ActiveCommand<'_>) {
    let fname = apc.filename.as_c_str();
    let short = apc.shortname.as_ref().map(SharedCStr::as_c_str);
    let tail = &fname[apc.tail..];
    let ignore_case = reovim_base::live_state::file_ignore_case();
    let last = apc.last_pattern.borrow().clone();
    let mut start = apc.index.get();
    let found = loop {
        if reovim_base::editor_globals::got_int() {
            break None;
        }
        let buffer = apc.buffer.number();
        // The table is only looked at here. A program runs when it is free again.
        let candidate = registry::find(apc.event, start, apc.size, |place, ac| {
            let pat = ac.pattern.as_ref()?;
            if last.as_ref().is_some_and(|last| Rc::ptr_eq(last, pat)) {
                return Some(Candidate::SamePattern(place));
            }
            if apc.group != -3 && apc.group != pat.group {
                return None;
            }
            let matches = match pat.scope.buffer() {
                Some(number) => Some(number == buffer),
                None => match_without_program(pat, tail, ignore_case),
            };
            match matches {
                Some(true) => Some(Candidate::Matches(place, Rc::clone(pat))),
                Some(false) => None,
                None => Some(Candidate::Unsure(place, Rc::clone(pat))),
            }
        });
        match candidate {
            None => break None,
            Some(Candidate::SamePattern(place)) => break Some((place, None)),
            Some(Candidate::Matches(place, pat)) => break Some((place, Some(pat))),
            Some(Candidate::Unsure(place, pat)) => {
                if match_program(&pat, fname, short, tail, ignore_case) {
                    break Some((place, Some(pat)));
                }
                start = place + 1;
            }
        }
    };
    let Some((place, new_pattern)) = found else {
        execution_stack::replace_name(None);
        apc.last_pattern.replace(None);
        apc.index.set(usize::MAX);
        return;
    };
    if let Some(pat) = new_pattern {
        let text = stack_name(&pat, apc.event);
        if reovim_base::option_values::VERBOSE.get() >= 8 {
            super::retired::reovim_autocmd_execution_verbose(0, None);
            super::retired::reovim_autocmd_execution_verbose(1, Some(&text));
            super::retired::reovim_autocmd_execution_verbose(2, None);
        }
        execution_stack::replace_name(Some(Name::Shared(text)));
        // Deleting the autocommand while it runs does not free the pattern that is held here.
        apc.last_pattern.replace(Some(pat));
    }
    apc.index.set(place);
    super::retired::line_breakcheck();
}
/// nvim's `au_callback()`: calls `held`, of the autocommand `id`. True when that shall be deleted.
fn callback(held: &HeldCallback, id: i64, apc: &ActiveCommand<'_>) -> bool {
    let Some((engine, reference)) = held.get().script() else {
        let mut ret = Value::unknown();
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
            held.get(),
            &mut [Value::unknown()],
            &mut ret,
        );
        return false;
    };
    const EMPTY_PAIR: ApiPair = ApiPair {
        key: ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
        value: ApiObject {
            kind: 0,
            data: ApiData { integer: 0 },
        },
    };
    let mut pairs = [EMPTY_PAIR; 7];
    let mut size = 0;
    let mut put = |key: &'static core::ffi::CStr, value: ApiObject| {
        pairs[size] = ApiPair {
            key: ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            value,
        };
        size += 1;
    };
    put(c"id", integer(id));
    put(
        c"event",
        ApiObject {
            kind: 4,
            data: ApiData {
                string: event_string(apc.event),
            },
        },
    );
    let matched = reovim_base::editor_globals::AUTOCMD_MATCH.get();
    put(
        c"file",
        string(apc.original_file.as_ref().map(SharedCStr::as_c_str)),
    );
    put(c"match", string(matched.as_ref().map(SharedCStr::as_c_str)));
    put(
        c"buf",
        integer(reovim_base::editor_globals::autocmd_bufnr() as i64),
    );
    if let Some(data) = apc.data {
        put(c"data", *data);
    }
    let group = apc
        .last_pattern
        .borrow()
        .as_ref()
        .map_or(-1, |pat| pat.group);
    match callback_group_action(group) {
        CallbackGroupAction::Abort => std::process::abort(),
        CallbackGroupAction::Omit => {}
        CallbackGroupAction::Include(g) => put(c"group", integer(g)),
    }
    let arg = ApiObject {
        kind: 6,
        data: ApiData {
            dict: ApiDict {
                size,
                capacity: 7,
                items: pairs.as_mut_ptr(),
            },
        },
    };
    if engine != crate::script::ScriptEngine::Lua {
        let table = crate::script::api_object::from_api(&arg);
        return script_callback(reference, table);
    }
    crate::script::Call::new(&[arg], crate::script::Keep::Truth).is_true(reference, None)
}
/// Native (kind 5) autocmd callbacks receive the same table as Lua callbacks.
/// Native callbacks can request detachment, and a native panic also detaches.
fn script_callback(id: i32, table: crate::script::Object) -> bool {
    use crate::script::{AutocmdEvent, NativeEvent, NativeRef, Object, native};
    let Object::Dict(fields) = table else {
        unreachable!("autocmd argument is a dict")
    };
    let mut event = AutocmdEvent {
        id: -1,
        event: String::new(),
        group: None,
        file: String::new(),
        r#match: String::new(),
        buf: 0,
        data: Object::Nil,
    };
    for (key, value) in fields {
        match (key.as_str(), value) {
            ("id", Object::Int(i)) => event.id = i,
            ("event", Object::Str(s)) => event.event = s,
            ("group", Object::Int(i)) => event.group = Some(i),
            ("file", Object::Str(s)) => event.file = s,
            ("match", Object::Str(s)) => event.r#match = s,
            ("buf", Object::Int(i)) => event.buf = i as i32,
            ("data", value) => event.data = value,
            _ => {}
        }
    }
    native::call(NativeRef(id), &NativeEvent::Autocmd(&event)).detaches()
}
impl LineSource for ActiveCommand<'_> {
    /// The command of the next autocommand; an empty one for a callback, which runs here.
    fn next_line(&self, _: i32, _: i32, _: bool) -> Option<SourceLine> {
        getnext(self)
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Autocommand
    }
}
fn getnext(apc: &ActiveCommand<'_>) -> Option<SourceLine> {
    next(apc);
    if apc.last_pattern.borrow().is_none() {
        return None;
    }
    let place = apc.index.get();
    let command = registry::find(apc.event, place, apc.size, |at, ac| {
        (at == place).then(|| (ac.handler.clone(), ac.id, ac.script, ac.once, ac.nested))
    });
    // Without a handler it was deleted at the prompt of the message in `next`.
    let line = if let Some((Some(handler), id, script, once, nested)) = command {
        if reovim_base::option_values::VERBOSE.get() >= 9 {
            super::retired::reovim_autocmd_execution_verbose(3, None);
            super::retired::reovim_autocmd_execution_verbose(4, Some(&handler.text()));
            super::retired::reovim_autocmd_execution_verbose(5, None);
        }
        super::retired::set_nested(nested);
        reovim_base::editor_globals::CURRENT_SCRIPT.set(script);
        execution_stack::set_definition(script);
        match handler {
            Handler::Command(command) => {
                if once {
                    registry::delete_at(apc.event, place);
                }
                SourceLine::copy_of(command.to_bytes())
            }
            Handler::Callback(held) => {
                if once {
                    // `:doautocmd` in the callback must not find it again.
                    registry::hide(apc.event, place);
                }
                let remove = callback(&held, id, apc);
                // The callback can have changed the table, but no place in it while commands run.
                if once || remove {
                    registry::delete_at(apc.event, place);
                }
                SourceLine::copy_of(&[])
            }
        }
    } else {
        SourceLine::copy_of(&[])
    };
    apc.index.set(if place < apc.size {
        place + 1
    } else {
        usize::MAX
    });
    Some(line)
}
/// `has_autocmd()`: whether an autocommand of `event` is for the file `short` or for `buffer`.
pub fn has_match(event: i32, short: &CStr, buffer: Option<LiveBuffer<'_>>) -> bool {
    let tail = crate::paths::native::path_tail_slice(short.to_bytes()).len();
    let tail = &short[short.count_bytes() - tail..];
    let full = crate::paths::native::full_name_text(short, false);
    // BACKSLASH_IN_FILENAME: forward_slash() on a copy of the short name and on the full one.
    #[cfg(windows)]
    let [full, short] = [full.as_c_str(), short].map(|name| {
        let mut name = name.to_bytes_with_nul().to_vec();
        reovim_base::paths::forward_slash_bytes(&mut name);
        std::ffi::CString::from_vec_with_nul(name).expect("one NUL ends the name")
    });
    #[cfg(windows)]
    let short = short.as_c_str();
    let target = buffer.map(LiveBuffer::number);
    let ignore_case = reovim_base::live_state::file_ignore_case();
    let mut start = 0;
    // The table is only looked at in `find`. A program runs when it is free again.
    while let Some((place, unsure)) = registry::find(event, start, usize::MAX, |place, ac| {
        let pat = ac.pattern.as_ref()?;
        let matches = match pat.scope.buffer() {
            Some(number) => Some(Some(number) == target),
            None => match_without_program(pat, tail, ignore_case),
        };
        match matches {
            Some(true) => Some((place, None)),
            Some(false) => None,
            None => Some((place, Some(Rc::clone(pat)))),
        }
    }) {
        let matched =
            unsure.is_none_or(|pat| match_program(&pat, &full, Some(short), tail, ignore_case));
        if matched {
            return true;
        }
        start = place + 1;
    }
    false
}
/// Runs the autocommands of `TermResponse` for `sequence`, what the terminal has sent.
pub(crate) fn termresponse(sequence: &[u8]) {
    let mut pair = ApiPair {
        key: ApiString {
            data: c"sequence".as_ptr().cast_mut().cast(),
            size: 8,
        },
        value: ApiObject {
            kind: 4,
            data: ApiData {
                string: ApiString {
                    data: sequence.as_ptr().cast_mut(),
                    size: sequence.len(),
                },
            },
        },
    };
    let data = ApiObject {
        kind: 6,
        data: ApiData {
            dict: ApiDict {
                size: 1,
                capacity: 1,
                items: &mut pair,
            },
        },
    };
    let request = AutoEvent::new(RESPONSE_EVENT, BufferNumber::NONE);
    super::dispatch::fire_group(request.forced(), -3, Some(&data));
    super::retired::termresponse_changed.store(true, core::sync::atomic::Ordering::Relaxed);
}

// Compile-time values that replaced `ExecutionHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `EVENT_TERMRESPONSE`
pub(crate) const RESPONSE_EVENT: i32 = 123;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_name_bytes_valid_and_unknown() {
        assert!(!event_name_bytes(0).is_empty());
        assert_eq!(event_name_bytes(-1), b"Unknown");
        assert_eq!(event_name_bytes(super::super::COUNT), b"Unknown");
        assert_eq!(event_name_bytes(9999), b"Unknown");
    }

    #[test]
    fn format_two_str_template_standard_and_truncation() {
        let mut buf = [0xAAu8; 64];
        let n =
            format_two_str_template(b"%s Autocommands for \"%s\"", b"BufRead", b"*.rs", &mut buf);
        assert_eq!(&buf[..n], b"BufRead Autocommands for \"*.rs\"");
        assert_eq!(buf[n], 0);

        // Truncation at capacity - 1 with guaranteed NUL terminator
        let mut small = [0xAAu8; 10];
        let n2 = format_two_str_template(b"%s:%s", b"abcdef", b"123456", &mut small);
        assert_eq!(n2, 9);
        assert_eq!(&small[..9], b"abcdef:12");
        assert_eq!(small[9], 0);

        // Escaped percent sign
        let mut esc = [0u8; 32];
        let n3 = format_two_str_template(b"100%% %s/%s", b"a", b"b", &mut esc);
        assert_eq!(&esc[..n3], b"100% a/b");
        assert_eq!(esc[n3], 0);

        // Empty output buffer is a no-op
        assert_eq!(format_two_str_template(b"%s", b"x", b"y", &mut []), 0);
    }

    #[test]
    fn match_fast_pattern_cases() {
        assert_eq!(
            match_fast_pattern(FastPatternKind::Any, b"*", b"anything.rs", false),
            Some(true)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Literal, b"Makefile", b"Makefile", false),
            Some(true)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Literal, b"Makefile", b"makefile", false),
            Some(false)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Literal, b"Makefile", b"makefile", true),
            Some(true)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Suffix, b"*.rs", b"main.rs", false),
            Some(true)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Suffix, b"*.rs", b"MAIN.RS", true),
            Some(true)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Suffix, b"*.rs", b"rs", false),
            Some(false)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Prefix, b"foo*", b"foobar", false),
            Some(true)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Prefix, b"foo*", b"FOOBAR", true),
            Some(true)
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Prefix, b"foo*", b"fo", false),
            Some(false)
        );
        // Non-ASCII and embedded newline fall back to regex (None)
        assert_eq!(
            match_fast_pattern(FastPatternKind::Any, b"*", "한글.rs".as_bytes(), false),
            None
        );
        assert_eq!(
            match_fast_pattern(FastPatternKind::Any, b"*", b"foo\nbar", false),
            None
        );
    }

    #[test]
    fn callback_group_action_variants() {
        assert_eq!(callback_group_action(-2), CallbackGroupAction::Abort);
        assert_eq!(callback_group_action(-1), CallbackGroupAction::Omit);
        assert_eq!(callback_group_action(-3), CallbackGroupAction::Omit);
        assert_eq!(callback_group_action(-4), CallbackGroupAction::Omit);
        assert_eq!(callback_group_action(5), CallbackGroupAction::Include(5));
    }
}
