//! Pattern reuse, compilation and registry insertion preserve Native service ordering.
use super::{
    local_number, normalize,
    registry::{self, Command, Handler, HeldCallback, Pattern, PatternKind, PatternScope},
};
use crate::regex::SharedRegex;
use crate::value::abi_types::{AutocmdAction, AutocmdRequest};
use core::{
    ffi::CStr,
    ptr,
    sync::atomic::{AtomicU64, Ordering},
};
use reovim_base::arena::TabpageId;
use reovim_base::buffer_store::BufferNumber;
use reovim_base::globals_retired::{
    RegexCompileKey, regex_compile_options_key, regex_program_embeds_state,
};
use reovim_base::live_state::regexpengine;
use reovim_base::typed_refs::win;
use std::cell::{OnceCell, RefCell};
use std::ffi::CString;
use std::rc::Rc;
use std::sync::OnceLock;

pub(super) static REGEX_COMPILES: AtomicU64 = AtomicU64::new(0);
pub(super) static REGEX_EXECS: AtomicU64 = AtomicU64::new(0);

const INTERNED_REGEX_MAX: usize = 512;

struct InternedRegexEntry {
    pat: Box<[u8]>,
    compile_opts: RegexCompileKey,
    regex: SharedRegex,
    whole_path: bool,
    last_used: u64,
}

impl InternedRegexEntry {
    fn order(&self, pat: &[u8], compile_opts: RegexCompileKey) -> core::cmp::Ordering {
        self.pat
            .as_ref()
            .cmp(pat)
            .then_with(|| self.compile_opts.cmp(&compile_opts))
    }
}

thread_local! {
    static INTERNED_REGEX: RefCell<Vec<InternedRegexEntry>> = const { RefCell::new(Vec::new()) };
    static INTERNED_REGEX_TICK: core::cell::Cell<u64> = const { core::cell::Cell::new(0) };
}

#[inline]
fn next_intern_tick() -> u64 {
    INTERNED_REGEX_TICK.with(|t| {
        let next = t.get().wrapping_add(1);
        t.set(next);
        next
    })
}

/// The program of the fast pattern `text`, that was defined while `'regexpengine'` was `engine`.
pub(super) fn compile_late(text: &[u8], engine: i64) -> Option<SharedRegex> {
    if engine == regexpengine() {
        return intern_or_compile_regex(text).map(|(regex, _)| regex);
    }
    let (translated, _) = super::retired::file_pat_to_reg_pat(text)?;
    let with_engine = [format!("\\%#={engine}").as_bytes(), translated.to_bytes()].concat();
    REGEX_COMPILES.fetch_add(1, Ordering::Relaxed);
    SharedRegex::compile(&CString::new(with_engine).ok()?, 1)
}

/// The compiled form of a file pattern, shared with earlier autocmds that have the same one, and
/// whether it is for whole paths.
#[inline(never)]
pub(super) fn intern_or_compile_regex(pat_slice: &[u8]) -> Option<(SharedRegex, bool)> {
    let compile_opts = regex_compile_options_key();
    if let Some(hit) = INTERNED_REGEX.with_borrow_mut(|cache| {
        let i = cache
            .binary_search_by(|e| e.order(pat_slice, compile_opts))
            .ok()?;
        cache[i].last_used = next_intern_tick();
        Some((cache[i].regex.clone(), cache[i].whole_path))
    }) {
        return Some(hit);
    }
    let (translated, whole_path) = super::retired::file_pat_to_reg_pat(pat_slice)?;
    let regex = SharedRegex::compile(&translated, 1)?;
    REGEX_COMPILES.fetch_add(1, Ordering::Relaxed);
    if regex_program_embeds_state() {
        // Right only for the autocmd being defined now, never for a later one.
        return Some((regex, whole_path));
    }
    let evicted = INTERNED_REGEX.with_borrow_mut(|cache| {
        let evicted = (cache.len() >= INTERNED_REGEX_MAX)
            .then(|| {
                cache
                    .iter()
                    .enumerate()
                    .filter(|(_, e)| !e.regex.is_shared())
                    .min_by_key(|(_, e)| e.last_used)
                    .map(|(i, _)| i)
            })
            .flatten()
            .map(|i| cache.remove(i));
        if let Err(idx) = cache.binary_search_by(|e| e.order(pat_slice, compile_opts)) {
            cache.insert(
                idx,
                InternedRegexEntry {
                    pat: pat_slice.into(),
                    compile_opts,
                    regex: regex.clone(),
                    whole_path,
                    last_used: next_intern_tick(),
                },
            );
        }
        evicted
    });
    drop(evicted);
    Some((regex, whole_path))
}

pub(super) fn free_interned_regexes() {
    INTERNED_REGEX.with(|c| {
        c.borrow_mut().clear();
    });
}

pub(super) fn maybe_dump_stats() {
    static STATS_PATH: OnceLock<Option<String>> = OnceLock::new();
    let path = STATS_PATH.get_or_init(|| std::env::var("RVI_AU_PAT_STATS").ok());
    if let Some(p) = path {
        let s = format!(
            "{} {}\n",
            REGEX_COMPILES.load(Ordering::Relaxed),
            REGEX_EXECS.load(Ordering::Relaxed)
        );
        let _ = std::fs::write(p, s);
    }
}
thread_local! {
    /// The buffers of the events whose autocommands run (`arg_bufnr`), the innermost last. The number
    /// becomes 0 when the buffer is wiped out.
    static ACTIVE_BUFFERS: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

/// The place of an event in the list of those that run; it ends when this is dropped.
pub(super) struct ActiveBuffer(usize);

impl ActiveBuffer {
    pub(super) fn enter(buffer: i32) -> Self {
        ACTIVE_BUFFERS.with_borrow_mut(|buffers| {
            buffers.push(buffer);
            Self(buffers.len() - 1)
        })
    }

    /// The buffer now, 0 when it was wiped out.
    pub(super) fn number(&self) -> i32 {
        ACTIVE_BUFFERS.with_borrow(|buffers| buffers.get(self.0).copied().unwrap_or(0))
    }
}

impl Drop for ActiveBuffer {
    fn drop(&mut self) {
        ACTIVE_BUFFERS.with_borrow_mut(|buffers| buffers.truncate(self.0));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FastPatternKind {
    Any,
    Suffix,
    Literal,
    Prefix,
}

#[inline]
fn is_plain_ascii_pat_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'.' | b':')
}

#[inline]
pub(crate) fn classify_fast_pattern(pat: &[u8]) -> Option<FastPatternKind> {
    if !pat.is_empty() && pat.iter().all(|&b| b == b'*') {
        Some(FastPatternKind::Any)
    } else if pat.is_empty() || pat.iter().all(|&b| is_plain_ascii_pat_byte(b)) {
        Some(FastPatternKind::Literal)
    } else if pat.len() >= 2
        && pat[0] == b'*'
        && pat[1..].iter().all(|&b| is_plain_ascii_pat_byte(b))
    {
        Some(FastPatternKind::Suffix)
    } else if pat.len() >= 2
        && pat[pat.len() - 1] == b'*'
        && pat[..pat.len() - 1]
            .iter()
            .all(|&b| is_plain_ascii_pat_byte(b))
    {
        Some(FastPatternKind::Prefix)
    } else {
        None
    }
}

#[inline]
pub(crate) fn resolve_group(group: i32, current: i32) -> i32 {
    if group == -3 { current } else { group }
}

#[inline]
pub(crate) fn matches_pattern_entry(
    pat_group: i32,
    pat_bytes: &[u8],
    findgroup: i32,
    target: &[u8],
) -> bool {
    pat_group == findgroup && pat_bytes == target
}

/// A text of its own; it ends before the first NUL.
fn own_text(bytes: &[u8]) -> Rc<CStr> {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    CString::new(&bytes[..end]).unwrap_or_default().into()
}

/// Notes the state that the first autocommand of `event` is compared with, so that the event does not
/// come at once.
fn note_state_before_first(event: i32) {
    if event == EVENTS[0] && !registry::has_commands(EVENTS[0]) {
        let mut mode = [0u8; 4];
        super::retired::get_mode(&mut mode);
        let len = mode.iter().position(|&b| b == 0).unwrap_or(3);
        reovim_base::editor_globals::set_last_mode(&mode[..len]);
    }
    if (event == EVENTS[1] || event == EVENTS[2]) && !registry::has_commands(event) {
        let window = reovim_base::live_state::current_window();
        reovim_base::live_state::note_cursormoved_window(window);
        if let Some(window) = window {
            reovim_base::editor_globals::LAST_CURSORMOVED.set(window.read(win::CURSOR));
        }
    }
    if (event == EVENTS[3] || event == EVENTS[4])
        && !registry::has_commands(EVENTS[3])
        && !registry::has_commands(EVENTS[4])
    {
        let saved = reovim_base::live_state::current_tab();
        for tab in TabpageId::all() {
            if let Some(current) = reovim_base::live_state::current_tab() {
                super::retired::unuse_tabpage(current);
            }
            super::retired::use_tabpage(Some(tab));
            super::retired::snapshot_windows_scroll_size();
        }
        if let Some(current) = reovim_base::live_state::current_tab() {
            super::retired::unuse_tabpage(current);
        }
        super::retired::use_tabpage(saved);
    }
}

/// A pattern for `text`, which is normalized; `buffer` is the number in a `<buffer=N>`. `None` after an
/// error message.
fn new_pattern(event: i32, text: &[u8], buffer: Option<i32>, group: i32) -> Option<Rc<Pattern>> {
    // Neovim refuses a pattern that is longer than its text up to the first NUL.
    let own = CString::new(text).ok()?;
    let (scope, kind, regex) = if let Some(number) = buffer {
        if number == 0 || !BufferNumber::from(number).is_live() {
            crate::message::semsg_fmt(
                c"E680: <buffer=%d>: invalid buffer number ",
                &[crate::message::FormatArg::Signed(i64::from(number))],
            );
            return None;
        }
        (PatternScope::buffer_local(number), PatternKind::Tail, None)
    } else if let Some(fast) = classify_fast_pattern(text) {
        (PatternScope::FILE_NAMES, PatternKind::Fast(fast), None)
    } else {
        let (regex, whole_path) = intern_or_compile_regex(text)?;
        let kind = if whole_path {
            PatternKind::WholePath
        } else {
            PatternKind::Tail
        };
        (PatternScope::FILE_NAMES, kind, Some(regex))
    };
    note_state_before_first(event);
    Some(Rc::new(Pattern {
        text: own,
        group,
        scope,
        kind,
        regex: RefCell::new(regex),
        engine: regexpengine(),
        name: OnceCell::new(),
    }))
}

/// Defines an autocommand; false when that was refused.
pub(crate) fn register(request: &AutocmdRequest<'_>) -> bool {
    let &AutocmdRequest {
        event,
        pattern: text,
        group,
        ..
    } = request;
    debug_assert!(group != 0);
    let group = resolve_group(group, crate::autocmd::groups::current_group());
    let mut normalized = [0u8; 25];
    let (text, buffer) = if super::is_buflocal_pattern(text) {
        let number = local_number(text);
        normalize(&mut normalized, text, number);
        let text = CStr::from_bytes_until_nul(&normalized).map_or(&[][..], CStr::to_bytes);
        (text, Some(number))
    } else {
        (text, None)
    };
    let shared = registry::last_pattern(event)
        .filter(|last| matches_pattern_entry(last.group, last.text.as_bytes(), group, text));
    let Some(pattern) = shared.or_else(|| new_pattern(event, text, buffer, group)) else {
        return false;
    };
    let handler = match request.action {
        AutocmdAction::Command(command) => Handler::Command(own_text(command)),
        AutocmdAction::Callback(callback) => Handler::Callback(HeldCallback::copy_of(callback)),
    };
    let mut script = reovim_base::editor_globals::CURRENT_SCRIPT.get();
    script.line += crate::value::execution_stack::line();
    crate::upcalls::reovim_lua_set_sctx(&mut script);
    registry::add(
        event,
        Command {
            pattern: Some(pattern),
            id: request.id,
            desc: request.desc.map(own_text),
            handler: Some(handler),
            script,
            once: request.once,
            nested: request.nested,
        },
    );
    true
}

#[allow(clippy::too_many_arguments)]
pub(super) fn event_modify_bytes(
    event: i32,
    text: &[u8],
    once: bool,
    nested: i32,
    command: &[u8],
    del: bool,
    group: i32,
) -> i32 {
    debug_assert!(!text.is_empty() || del);
    let adding = !command.is_empty();
    let findgroup = resolve_group(group, crate::autocmd::groups::current_group());
    if text.is_empty() && del {
        registry::reovim_autocmd_delete_group_event(event, findgroup, ptr::null());
        return 1;
    }
    let mut rest = text;
    let mut normalized = [0u8; 25];
    loop {
        let (off, len) = reovim_base::text::autocmd_pattern_span_bytes(rest);
        if len == 0 {
            break;
        }
        let raw_pat = &rest[off..off + len];
        rest = &rest[off + len..];
        let target_bytes = if super::is_buflocal_pattern(raw_pat) {
            let number = local_number(raw_pat);
            normalize(&mut normalized, raw_pat, number);
            CStr::from_bytes_until_nul(&normalized).map_or(&[][..], CStr::to_bytes)
        } else {
            raw_pat
        };
        if del {
            debug_assert!(!target_bytes.is_empty());
            registry::delete_matching(
                event,
                |pat| {
                    matches_pattern_entry(pat.group, pat.text.as_bytes(), findgroup, target_bytes)
                },
                || {},
            );
        }
        if adding {
            register(&AutocmdRequest {
                id: 0,
                event,
                pattern: target_bytes,
                group,
                once,
                nested: nested != 0,
                desc: None,
                action: AutocmdAction::Command(command),
            });
        }
    }
    registry::cleanup();
    1
}

pub(super) fn all_events_bytes(
    text: &[u8],
    once: bool,
    nested: i32,
    command: &[u8],
    del: bool,
    group: i32,
) {
    for e in 0..crate::autocmd::registry::COUNT {
        if event_modify_bytes(e, text, once, nested, command, del, group) == 0 {
            return;
        }
    }
}
/// Deletes the autocommands of `event` in `group` that have one of the patterns in `text`, all of
/// them when it is empty.
pub(crate) fn delete_event(group: i32, event: i32, text: &[u8]) -> bool {
    event_modify_bytes(event, text, false, 0, &[], true, group) != 0
}
/// Removes the autocommands of `buffer`, which may be gone by now: only its number is used.
pub fn reovim_autocmd_remove_buffer(buffer: BufferNumber) {
    let buf_num = i32::from(buffer);
    ACTIVE_BUFFERS.with_borrow_mut(|buffers| {
        for active in buffers.iter_mut().filter(|active| **active == buf_num) {
            *active = 0;
        }
    });
    for e in 0..crate::autocmd::registry::COUNT {
        registry::delete_matching(
            e,
            |pat| pat.scope.is_of_buffer(buf_num),
            || {
                if reovim_base::option_values::VERBOSE.get() >= 6 {
                    super::retired::verbose_enter();
                    crate::message::smsg_fmt(
                        0,
                        c"auto-removing autocommand: %s <buffer=%d>",
                        &[
                            crate::message::FormatArg::Str(super::event_name(e)),
                            crate::message::FormatArg::Signed(i64::from(buf_num)),
                        ],
                    );
                    super::retired::verbose_leave();
                }
            },
        );
    }
    registry::cleanup();
}
// Compile-time values that replaced `RegistrationHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `{EVENT_MODECHANGED, EVENT_CURSORMOVED, EVENT_CURSORMOVEDI, EVENT_WINSCROLLED, EVENT_WINRESIZED}`
pub(crate) const EVENTS: [i32; 5] = [84, 39, 41, 144, 143];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_fast_pattern_variants() {
        assert_eq!(classify_fast_pattern(b"*"), Some(FastPatternKind::Any));
        assert_eq!(classify_fast_pattern(b"***"), Some(FastPatternKind::Any));
        assert_eq!(classify_fast_pattern(b""), Some(FastPatternKind::Literal));
        assert_eq!(
            classify_fast_pattern(b"Makefile"),
            Some(FastPatternKind::Literal)
        );
        assert_eq!(
            classify_fast_pattern(b"a_b-c+d.e:1"),
            Some(FastPatternKind::Literal)
        );
        assert_eq!(
            classify_fast_pattern(b"*.rs"),
            Some(FastPatternKind::Suffix)
        );
        assert_eq!(
            classify_fast_pattern(b"term://*"),
            None, // contains '/'
        );
        assert_eq!(
            classify_fast_pattern(b"foo*"),
            Some(FastPatternKind::Prefix)
        );
        assert_eq!(classify_fast_pattern(b"a*b"), None);
        assert_eq!(classify_fast_pattern(b"*.{c,h}"), None);
        assert_eq!(classify_fast_pattern(b"foo?"), None);
        assert_eq!(classify_fast_pattern(b"*.[ch]"), None);
        assert_eq!(classify_fast_pattern("*.한글".as_bytes()), None);
    }

    #[test]
    fn resolve_group_takes_the_current_one_for_all() {
        assert_eq!(resolve_group(-3, 7), 7);
        assert_eq!(resolve_group(4, 7), 4);
        assert_eq!(resolve_group(-1, 7), -1);
    }

    #[test]
    fn a_wiped_buffer_is_gone_for_each_event_that_runs_for_it() {
        let outer = ActiveBuffer::enter(3);
        let inner = ActiveBuffer::enter(4);
        ACTIVE_BUFFERS.with_borrow_mut(|buffers| buffers[0] = 0);
        assert_eq!((outer.number(), inner.number()), (0, 4));
        drop(inner);
        assert_eq!(ACTIVE_BUFFERS.with_borrow(Vec::len), 1);
        drop(outer);
        assert_eq!(ACTIVE_BUFFERS.with_borrow(Vec::len), 0);
    }

    #[test]
    fn own_text_ends_at_the_first_nul() {
        assert_eq!(&*own_text(b"echo\0x"), c"echo");
        assert_eq!(&*own_text(b""), c"");
    }

    #[test]
    fn matches_pattern_entry_checks_group_and_bytes() {
        assert!(matches_pattern_entry(2, b"*.rs", 2, b"*.rs"));
        assert!(!matches_pattern_entry(2, b"*.rs", 3, b"*.rs"));
        assert!(!matches_pattern_entry(2, b"*.rs", 2, b"*.ts"));
    }
}
