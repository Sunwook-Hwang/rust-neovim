//! Pattern reuse, compilation and registry insertion preserve Native service ordering.
use super::{field, local_number, normalize, registry};
use crate::regex::SharedRegex;
use crate::{
    garray::GArray,
    script::api_object::ApiObject,
    value::abi_types::{Command, Pattern, PatternRegex},
    value::{Callback, CallbackPayload, abi_types::ScriptContext, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    num::NonZeroU32,
    ops::ControlFlow,
    ptr,
    sync::atomic::{AtomicU64, Ordering},
};
use reovim_base::globals_retired::{
    RegexCompileKey, regex_compile_options_key, regex_program_embeds_state,
};
use std::cell::RefCell;
use std::ffi::CString;
use std::sync::OnceLock;

pub(super) static REGEX_COMPILES: AtomicU64 = AtomicU64::new(0);
pub(super) static REGEX_EXECS: AtomicU64 = AtomicU64::new(0);

const INTERNED_REGEX_MAX: usize = 512;

struct InternedRegexEntry {
    pat: Box<[u8]>,
    compile_opts: RegexCompileKey,
    regex: SharedRegex,
    allow_dirs: i8,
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
    static PATTERN_REGEXES: RefCell<PatternRegexes> = RefCell::default();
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

/// The compiled form of a file pattern, shared with earlier autocmds that have the same one.
#[inline(never)]
pub(super) fn intern_or_compile_regex(pat_slice: &[u8]) -> Option<(SharedRegex, i8)> {
    let compile_opts = regex_compile_options_key();
    if let Some(hit) = INTERNED_REGEX.with_borrow_mut(|cache| {
        let i = cache
            .binary_search_by(|e| e.order(pat_slice, compile_opts))
            .ok()?;
        cache[i].last_used = next_intern_tick();
        Some((cache[i].regex.clone(), cache[i].allow_dirs))
    }) {
        return Some(hit);
    }
    let (translated, allow_dirs) = translate_file_pattern(pat_slice)?;
    let regex = SharedRegex::compile(&translated, 1)?;
    REGEX_COMPILES.fetch_add(1, Ordering::Relaxed);
    if regex_program_embeds_state() {
        // Right only for the autocmd being defined now, never for a later one.
        return Some((regex, allow_dirs));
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
                    allow_dirs,
                    last_used: next_intern_tick(),
                },
            );
        }
        evicted
    });
    drop(evicted);
    Some((regex, allow_dirs))
}

/// `file_pat_to_reg_pat`: the regexp for a file pattern and whether it applies to whole paths.
fn translate_file_pattern(pat: &[u8]) -> Option<(CString, i8)> {
    let mut allow_dirs: i8 = 0;
    // SAFETY: `pat` is a valid byte range, `allow_dirs` is a live local, and the result is null or
    // an owned NUL-terminated string that is copied and freed once.
    unsafe {
        let range = pat.as_ptr_range();
        let regex = super::retired::file_pat_to_reg_pat(
            range.start,
            range.end,
            ptr::addr_of_mut!(allow_dirs).cast(),
            1,
        );
        if regex.is_null() {
            return None;
        }
        let translated = CStr::from_ptr(regex.cast()).to_owned();
        reovim_base::array_host::free(regex.cast());
        Some((translated, allow_dirs))
    }
}

/// The programs of all live patterns, indexed by [`PatternRegex`].
#[derive(Default)]
struct PatternRegexes {
    slots: Vec<Option<SharedRegex>>,
    free: Vec<PatternRegex>,
}

impl PatternRegexes {
    fn slot(&mut self, id: PatternRegex) -> &mut Option<SharedRegex> {
        &mut self.slots[id.0.get() as usize - 1]
    }
}

/// Keeps `regex` for a new pattern until [`release_regex`].
pub(super) fn hold_regex(regex: SharedRegex) -> PatternRegex {
    PATTERN_REGEXES.with_borrow_mut(|held| {
        let id = held.free.pop().unwrap_or_else(|| {
            held.slots.push(None);
            let count = u32::try_from(held.slots.len()).ok();
            PatternRegex(
                count
                    .and_then(NonZeroU32::new)
                    .expect("fewer than 2^32 patterns"),
            )
        });
        *held.slot(id) = Some(regex);
        id
    })
}

pub(super) fn release_regex(id: PatternRegex) {
    let regex = PATTERN_REGEXES.with_borrow_mut(|held| {
        held.free.push(id);
        held.slot(id).take()
    });
    drop(regex);
}

/// Whether the pattern's program matches `path`. The program execution leaves is the one kept.
pub(super) fn regex_matches(id: PatternRegex, path: &CStr, ignore_case: bool) -> bool {
    let Some(mut regex) = PATTERN_REGEXES.with_borrow_mut(|held| held.slot(id).clone()) else {
        return false;
    };
    let matched = regex.is_match(path, ignore_case);
    let previous = PATTERN_REGEXES.with_borrow_mut(|held| held.slot(id).replace(regex));
    drop(previous);
    matched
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
#[repr(C)]
pub struct ActiveCommand {
    pub last_pattern: *mut Pattern,
    pub index: usize,
    pub size: usize,
    pub original_file: *mut u8,
    pub filename: *mut u8,
    pub shortname: *mut u8,
    pub tail: *mut u8,
    pub group: i32,
    pub event: i32,
    pub script: ScriptContext,
    pub buffer: i32,
    pub data: *mut ApiObject,
    pub next: *mut ActiveCommand,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(i8)]
pub(crate) enum FastPatternKind {
    Any = -1,
    Suffix = -2,
    Literal = -3,
    Prefix = -4,
}

impl FastPatternKind {
    #[inline]
    pub(crate) fn from_allow_dirs(value: i8) -> Option<Self> {
        match value {
            -1 => Some(Self::Any),
            -2 => Some(Self::Suffix),
            -3 => Some(Self::Literal),
            -4 => Some(Self::Prefix),
            _ => None,
        }
    }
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
pub(crate) fn next_command_capacity(current: usize) -> usize {
    if current == 0 { 8 } else { current * 2 }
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

#[allow(clippy::too_many_arguments)]
fn register_bytes(
    id: i64,
    event: i32,
    text: &[u8],
    group: i32,
    once: bool,
    nested: bool,
    desc: Option<&[u8]>,
    command: Option<&[u8]>,
    callback: Option<*mut Callback>,
) -> i32 {
    debug_assert!(group != 0);
    let findgroup = resolve_group(group, crate::autocmd::groups::current_group());
    let local = super::is_buflocal_pattern(text);
    let mut number = 0;
    let mut normalized = [0u8; 25];
    let target_bytes = if local {
        number = local_number(text);
        normalize(&mut normalized, text, number);
        CStr::from_bytes_until_nul(&normalized).map_or(&[][..], CStr::to_bytes)
    } else {
        text
    };
    let length = target_bytes.len() as i32;
    // SAFETY: Caller upholds the Neovim `autocmd` registration C ABI and main-thread invariants.
    unsafe {
        registry::with_commands(event, |commands| {
            let mut pat = ptr::null_mut::<Pattern>();
            for ac in registry::commands_slice(commands).iter().rev() {
                if ac.pattern.is_null() {
                    continue;
                }
                let candidate = ac.pattern;
                let pat_bytes =
                    core::slice::from_raw_parts((*candidate).pattern, (*candidate).len as usize);
                if matches_pattern_entry((*candidate).group, pat_bytes, findgroup, target_bytes) {
                    pat = candidate;
                }
                break;
            }
            if pat.is_null() {
                if local && (number == 0 || super::retired::buflist_findnr(number).is_null()) {
                    crate::message::semsg_fmt(
                        c"E680: <buffer=%d>: invalid buffer number ".as_ptr().cast(),
                        &[crate::message::FormatArg::Signed(i64::from(number))],
                    );
                    return 0;
                }
                let (regex, allow_dirs) = if local {
                    (None, 0)
                } else if let Some(fast_kind) = classify_fast_pattern(target_bytes) {
                    (None, fast_kind as i8)
                } else if let Some((regex, allow_dirs)) = intern_or_compile_regex(target_bytes) {
                    (Some(hold_regex(regex)), allow_dirs)
                } else {
                    return 0;
                };
                pat = Box::into_raw(Box::new(Pattern {
                    refs: 0,
                    pattern: super::execution::duplicate_bytes(target_bytes),
                    regex,
                    group: 0,
                    len: length,
                    buffer: if local { number } else { 0 },
                    allow_dirs,
                    name: ptr::null_mut(),
                }));
                if event == EVENTS[0] && !registry::has_commands(EVENTS[0]) {
                    let mut mode = [0u8; 4];
                    super::retired::get_mode(mode.as_mut_ptr());
                    let len = mode.iter().position(|&b| b == 0).unwrap_or(3);
                    reovim_base::editor_globals::set_last_mode(&mode[..len]);
                }
                if (event == EVENTS[1] && !registry::has_commands(EVENTS[1]))
                    || (event == EVENTS[2] && !registry::has_commands(EVENTS[2]))
                {
                    *LAST_WINDOW = *WINDOW;
                    reovim_base::editor_globals::LAST_CURSORMOVED
                        .set(*field::<Position>(*WINDOW, CURSOR));
                }
                if (event == EVENTS[3] || event == EVENTS[4])
                    && !registry::has_commands(EVENTS[3])
                    && !registry::has_commands(EVENTS[4])
                {
                    let saved = *TAB;
                    let mut tab = *FIRST_TAB;
                    while !tab.is_null() {
                        super::retired::unuse_tabpage(*TAB);
                        super::retired::use_tabpage(tab);
                        super::retired::snapshot_windows_scroll_size();
                        tab = *field(tab, NEXT_TAB);
                    }
                    super::retired::unuse_tabpage(*TAB);
                    super::retired::use_tabpage(saved);
                }
                (*pat).group = resolve_group(group, crate::autocmd::groups::current_group());
            }
            (*pat).refs += 1;
            if commands.size == commands.capacity {
                let capacity = next_command_capacity(commands.capacity);
                commands.items = reovim_base::array_host::realloc(
                    commands.items.cast(),
                    capacity * size_of::<Command>(),
                )
                .cast();
                commands.capacity = capacity;
            }
            let ac = &mut *commands.items.add(commands.size);
            commands.size += 1;
            ac.pattern = pat;
            ac.id = id;
            if let Some(cmd_bytes) = command {
                ac.command = super::execution::duplicate_bytes(cmd_bytes);
                // Repeated deletion can reach callback_free after clearing command.
                // The inactive callback must carry a defined NONE value in Rust storage.
                ac.callback = Callback {
                    data: CallbackPayload {
                        pointer: ptr::null_mut(),
                    },
                    kind: 0,
                };
            } else if let Some(cb) = callback {
                ac.command = ptr::null_mut();
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_copy(
                    ptr::addr_of_mut!(ac.callback),
                    cb,
                );
            }
            ac.script = *SCRIPT;
            let stack = &*STACK;
            let item = stack.data.add((stack.len - 1) as usize * STACK_ITEM);
            ac.script.line += *field::<i32>(item.cast(), STACK_LINE);
            super::retired::nlua_set_sctx(ptr::addr_of_mut!(ac.script));
            ac.once = once;
            ac.nested = nested;
            ac.desc = desc.map_or(ptr::null_mut(), super::execution::duplicate_bytes);
            1
        })
    }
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
            registry::visit_matching_commands_mut(
                event,
                |pat, pat_bytes| {
                    matches_pattern_entry(pat.group, pat_bytes, findgroup, target_bytes)
                },
                |ac| {
                    registry::release(ac);
                    ControlFlow::Continue(())
                },
            );
        }
        if adding {
            let _ = register_bytes(
                0,
                event,
                target_bytes,
                group,
                once,
                nested != 0,
                None,
                Some(command),
                None,
            );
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
macro_rules! export {
    ($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
        /// # Safety
        /// Host, terminated strings and editor-owned storage follow Native registration contracts.
        #[allow(clippy::too_many_arguments)]
        pub unsafe fn $symbol($($arg:$ty,)*_h:*const c_void)->$ret{unsafe{($body)()}}
    };
}
pub(super) struct RegisterArgs {
    pub(super) id: i64,
    pub(super) event: i32,
    pub(super) text: *const u8,
    pub(super) length: i32,
    pub(super) group: i32,
    pub(super) once: bool,
    pub(super) nested: bool,
    pub(super) desc: *const u8,
    pub(super) command: *const u8,
    pub(super) callback: *mut Callback,
}

pub(super) fn reovim_autocmd_register(args: RegisterArgs) -> i32 {
    let text_bytes = super::groups::opt_cstr(args.text).map_or(&[][..], CStr::to_bytes);
    if args.length < 0 || (args.length as usize) > text_bytes.len() {
        return 0;
    }
    let desc_bytes = super::groups::opt_cstr(args.desc).map(CStr::to_bytes);
    let command_bytes = super::groups::opt_cstr(args.command).map(CStr::to_bytes);
    register_bytes(
        args.id,
        args.event,
        &text_bytes[..args.length as usize],
        args.group,
        args.once,
        args.nested,
        desc_bytes,
        command_bytes,
        (!args.callback.is_null()).then_some(args.callback),
    )
}
pub(super) fn reovim_autocmd_event_modify(
    event_number: i32,
    text: *const u8,
    once: bool,
    nested: i32,
    command: *const u8,
    del: bool,
    group: i32,
) -> i32 {
    event_modify_bytes(
        event_number,
        super::groups::opt_cstr(text).map_or(&[][..], CStr::to_bytes),
        once,
        nested,
        super::groups::opt_cstr(command).map_or(&[][..], CStr::to_bytes),
        del,
        group,
    )
}
pub(super) fn reovim_autocmd_all_events(
    text: *const u8,
    once: bool,
    nested: i32,
    command: *const u8,
    del: bool,
    group: i32,
) {
    all_events_bytes(
        super::groups::opt_cstr(text).map_or(&[][..], CStr::to_bytes),
        once,
        nested,
        super::groups::opt_cstr(command).map_or(&[][..], CStr::to_bytes),
        del,
        group,
    );
}
pub(super) fn reovim_autocmd_delete_event(group: i32, event_number: i32, text: *const u8) -> i32 {
    event_modify_bytes(
        event_number,
        super::groups::opt_cstr(text).map_or(&[][..], CStr::to_bytes),
        false,
        0,
        &[],
        true,
        group,
    )
}
export!(reovim_autocmd_remove_buffer,(buffer:*mut c_void)->(),|| {
    let buf_num = *field::<i32>(buffer, super::BUFFER_NUMBER);
    let mut active = *ACTIVE;
    while !active.is_null() {
        if (*active).buffer == buf_num {
            (*active).buffer = 0;
        }
        active = (*active).next;
    }
    for e in 0..crate::autocmd::registry::COUNT {
        registry::visit_matching_commands_mut(
            e,
            |pat, _| pat.buffer == buf_num,
            |ac| {
                registry::release(ac);
                if *VERBOSE >= 6 {
                    super::retired::verbose_enter();
                    crate::message::smsg_fmt(
                        0,
                        c"auto-removing autocommand: %s <buffer=%d>".as_ptr().cast(),
                        &[
                            crate::message::FormatArg::Str(
                                super::retired::EVENT_NAMES[e as usize].name,
                            ),
                            crate::message::FormatArg::Signed(i64::from(buf_num)),
                        ],
                    );
                    super::retired::verbose_leave();
                }
                ControlFlow::Continue(())
            },
        );
    }
    registry::cleanup();
});
crate::foundations::layout!(
    reovim_autocmd_registration_layout,
    ActiveCommand {
        last_pattern,
        index,
        size,
        original_file,
        filename,
        shortname,
        tail,
        group,
        event,
        script,
        buffer,
        data,
        next
    },
    Pattern {
        refs,
        pattern,
        regex,
        group,
        len,
        buffer,
        allow_dirs,
        name
    }
);

// Compile-time values that replaced `RegistrationHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `{EVENT_MODECHANGED, EVENT_CURSORMOVED, EVENT_CURSORMOVEDI, EVENT_WINSCROLLED, EVENT_WINRESIZED}`
pub(crate) const EVENTS: [i32; 5] = [84, 39, 41, 144, 143];
/// `&curwin`
pub(crate) const WINDOW: *const *mut c_void = crate::startup::globals_retired::curwin
    .get()
    .cast_const()
    .cast();
/// `&last_cursormoved_win`
pub(crate) const LAST_WINDOW: *mut *mut c_void =
    crate::startup::globals_retired::last_cursormoved_win
        .get()
        .cast();
/// `offsetof(win_T, w_cursor)`
pub(crate) const CURSOR: usize = reovim_base::typed_refs::win::CURSOR.offset();
/// `&curtab`
pub(crate) const TAB: *const *mut c_void = crate::startup::globals_retired::curtab
    .get()
    .cast_const()
    .cast();
/// `&first_tabpage`
pub(crate) const FIRST_TAB: *const *mut c_void = crate::startup::globals_retired::first_tabpage
    .get()
    .cast_const()
    .cast();
/// `offsetof(tabpage_T, tp_next)`
pub(crate) const NEXT_TAB: usize = reovim_base::typed_refs::tab::NEXT.offset();
/// `&current_sctx`
pub(crate) const SCRIPT: *const ScriptContext = crate::startup::globals_retired::current_sctx
    .get()
    .cast_const()
    .cast();
/// `&exestack`
pub(crate) const STACK: *const GArray = crate::value::abi_types::exestack.get().cast_const();
/// `sizeof(estack_T)`
pub(crate) const STACK_ITEM: usize = 32;
/// `offsetof(estack_T, es_lnum)`
pub(crate) const STACK_LINE: usize = 0;
/// `&active_apc_list`
pub(crate) const ACTIVE: *const *mut ActiveCommand =
    crate::autocmd::retired::active_apc_list.get().cast_const();
/// `&p_verbose`
pub(crate) const VERBOSE: *const i64 = crate::startup::globals_retired::p_verbose
    .get()
    .cast_const()
    .cast();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_pattern_kind_roundtrip() {
        for (raw, expected) in [
            (-1, Some(FastPatternKind::Any)),
            (-2, Some(FastPatternKind::Suffix)),
            (-3, Some(FastPatternKind::Literal)),
            (-4, Some(FastPatternKind::Prefix)),
            (0, None),
            (1, None),
            (-5, None),
        ] {
            assert_eq!(FastPatternKind::from_allow_dirs(raw), expected);
            if let Some(kind) = expected {
                assert_eq!(kind as i8, raw);
            }
        }
    }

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
    fn resolve_group_and_capacity_helpers() {
        assert_eq!(resolve_group(-3, 7), 7);
        assert_eq!(resolve_group(4, 7), 4);
        assert_eq!(resolve_group(-1, 7), -1);

        assert_eq!(next_command_capacity(0), 8);
        assert_eq!(next_command_capacity(8), 16);
        assert_eq!(next_command_capacity(32), 64);
    }

    #[test]
    fn matches_pattern_entry_checks_group_and_bytes() {
        assert!(matches_pattern_entry(2, b"*.rs", 2, b"*.rs"));
        assert!(!matches_pattern_entry(2, b"*.rs", 3, b"*.rs"));
        assert!(!matches_pattern_entry(2, b"*.rs", 2, b"*.ts"));
    }
}
