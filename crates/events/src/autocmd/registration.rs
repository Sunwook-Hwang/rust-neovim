//! Pattern reuse, compilation and registry insertion preserve Native service ordering.
use super::{field, local_number, local_pattern, normalize, pattern_span, registry};
use crate::{
    garray::{GArray, string_len},
    script::api_object::ApiObject,
    value::abi_types::{Command, Pattern},
    value::{Callback, CallbackPayload, abi_types::ScriptContext, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    mem::size_of,
    ptr,
    sync::atomic::{AtomicU64, Ordering},
};
use std::cell::RefCell;
use std::sync::OnceLock;

pub(super) static REGEX_COMPILES: AtomicU64 = AtomicU64::new(0);
pub(super) static REGEX_EXECS: AtomicU64 = AtomicU64::new(0);

const INTERNED_REGEX_MAX: usize = 512;

struct InternedRegexEntry {
    pat: Box<[u8]>,
    compile_opts: (i32, bool),
    prog: *mut c_void,
    allow_dirs: i8,
    refs: u32,
    last_used: u64,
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

#[inline(never)]
pub(super) fn intern_or_compile_regex(pat_slice: &[u8]) -> Option<(*mut c_void, i8)> {
    // SAFETY: Main-thread editor call; reads option globals used as regex cache key.
    let compile_opts = unsafe { reovim_base::globals_retired::regex_compile_options_key() };
    if let Some(hit) = INTERNED_REGEX.with(|c| {
        let mut cache = c.borrow_mut();
        cache
            .binary_search_by(|e| {
                e.pat
                    .as_ref()
                    .cmp(pat_slice)
                    .then_with(|| e.compile_opts.cmp(&compile_opts))
            })
            .ok()
            .map(|i| {
                cache[i].refs = cache[i].refs.saturating_add(1);
                cache[i].last_used = next_intern_tick();
                (cache[i].prog, cache[i].allow_dirs)
            })
    }) {
        return Some(hit);
    }
    let mut allow_dirs: i8 = 0;
    // SAFETY: `pat_slice` is a valid byte slice of length `pat_slice.len()` and `allow_dirs` is a live local.
    let regex = unsafe {
        super::retired::file_pat_to_reg_pat(
            pat_slice.as_ptr(),
            pat_slice.as_ptr().add(pat_slice.len()),
            ptr::addr_of_mut!(allow_dirs).cast(),
            1,
        )
    };
    let prog = if !regex.is_null() {
        // SAFETY: `regex` is a non-null NUL-terminated string just returned by `file_pat_to_reg_pat`.
        unsafe { super::retired::vim_regcomp(regex, 1).cast::<c_void>() }
    } else {
        ptr::null_mut()
    };
    // SAFETY: `ARRAYS` is initialised before any autocmd registration; `regex` is null or owned here and freed once.
    unsafe { reovim_base::array_host::free(regex.cast()) };
    if regex.is_null() || prog.is_null() {
        return None;
    }
    REGEX_COMPILES.fetch_add(1, Ordering::Relaxed);
    let evicted = INTERNED_REGEX.with(|c| {
        let mut cache = c.borrow_mut();
        let mut evicted_prog = ptr::null_mut();
        if cache.len() >= INTERNED_REGEX_MAX
            && let Some((evict_idx, _)) = cache
                .iter()
                .enumerate()
                .filter(|(_, e)| e.refs == 0)
                .min_by_key(|(_, e)| e.last_used)
        {
            evicted_prog = cache.remove(evict_idx).prog;
        }
        if let Err(idx) = cache.binary_search_by(|e| {
            e.pat
                .as_ref()
                .cmp(pat_slice)
                .then_with(|| e.compile_opts.cmp(&compile_opts))
        }) {
            cache.insert(
                idx,
                InternedRegexEntry {
                    pat: pat_slice.into(),
                    compile_opts,
                    prog,
                    allow_dirs,
                    refs: 1,
                    last_used: next_intern_tick(),
                },
            );
        }
        evicted_prog
    });
    if !evicted.is_null() {
        // SAFETY: `evicted` had `refs == 0` and was removed from `INTERNED_REGEX`.
        unsafe { super::retired::vim_regfree(evicted.cast()) };
    }
    Some((prog, allow_dirs))
}

pub(super) fn release_interned_regex(prog: *mut c_void) {
    if prog.is_null() {
        return;
    }
    INTERNED_REGEX.with(|c| {
        let mut cache = c.borrow_mut();
        if let Some(entry) = cache.iter_mut().find(|e| e.prog == prog) {
            entry.refs = entry.refs.saturating_sub(1);
        }
    });
}

pub(super) fn free_interned_regexes() {
    INTERNED_REGEX.with(|c| {
        for entry in c.borrow_mut().drain(..) {
            if !entry.prog.is_null() {
                // SAFETY: All autocmd patterns are torn down before process exit cleanup.
                unsafe { super::retired::vim_regfree(entry.prog.cast()) };
            }
        }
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
fn register(
    id: i64,
    event: i32,
    mut text: *const u8,
    mut length: i32,
    group: i32,
    once: bool,
    nested: bool,
    desc: *const u8,
    command: *const u8,
    callback: *mut Callback,
) -> i32 {
    // SAFETY: Caller upholds the Neovim `autocmd` registration C ABI and main-thread invariants.
    unsafe {
        debug_assert!(group != 0);
        if length > string_len(text) as i32 {
            return 0;
        }
        let findgroup = resolve_group(group, crate::autocmd::groups::current_group());
        let local = local_pattern(text, length);
        let mut number = 0;
        let mut normalized = [0u8; 25];
        if local {
            let pat_slice = if length > 0 {
                core::slice::from_raw_parts(text, length as usize)
            } else {
                &[]
            };
            number = local_number(pat_slice);
            normalize(&mut normalized, pat_slice, number);
            text = normalized.as_ptr();
            length = string_len(text) as i32;
        }
        let commands = crate::autocmd::registry::COMMANDS.add(event as usize);
        let target_bytes = core::slice::from_raw_parts(text, length as usize);
        let mut pat = ptr::null_mut::<Pattern>();
        let mut i = (*commands).size;
        while i > 0 {
            i -= 1;
            pat = (*(*commands).items.add(i)).pattern;
            if pat.is_null() {
                continue;
            }
            let pat_bytes = core::slice::from_raw_parts((*pat).pattern, (*pat).len as usize);
            if !matches_pattern_entry((*pat).group, pat_bytes, findgroup, target_bytes) {
                pat = ptr::null_mut();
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
            pat = reovim_base::array_host::alloc(size_of::<Pattern>()).cast();
            (*pat).name = ptr::null_mut();
            if local {
                (*pat).buffer = number;
                (*pat).regex = ptr::null_mut();
                (*pat).allow_dirs = 0;
            } else {
                (*pat).buffer = 0;
                if let Some(fast_kind) = classify_fast_pattern(target_bytes) {
                    (*pat).regex = ptr::null_mut();
                    (*pat).allow_dirs = fast_kind as i8;
                } else if let Some((prog, allow_dirs)) = intern_or_compile_regex(target_bytes) {
                    (*pat).regex = prog;
                    (*pat).allow_dirs = allow_dirs;
                } else {
                    reovim_base::array_host::free(pat.cast());
                    return 0;
                }
            }
            (*pat).refs = 0;
            (*pat).pattern = super::execution::duplicate_bytes(target_bytes);
            (*pat).len = length;
            if event == EVENTS[0]
                && (*crate::autocmd::registry::COMMANDS.add(EVENTS[0] as usize)).size == 0
            {
                super::retired::get_mode(MODE);
            }
            if (event == EVENTS[1]
                && (*crate::autocmd::registry::COMMANDS.add(EVENTS[1] as usize)).size == 0)
                || (event == EVENTS[2]
                    && (*crate::autocmd::registry::COMMANDS.add(EVENTS[2] as usize)).size == 0)
            {
                *LAST_WINDOW = *WINDOW;
                *LAST_CURSOR = *field::<Position>(*WINDOW, CURSOR);
            }
            if (event == EVENTS[3] || event == EVENTS[4])
                && (*crate::autocmd::registry::COMMANDS.add(EVENTS[3] as usize)).size == 0
                && (*crate::autocmd::registry::COMMANDS.add(EVENTS[4] as usize)).size == 0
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
        if (*commands).size == (*commands).capacity {
            let capacity = next_command_capacity((*commands).capacity);
            (*commands).items = reovim_base::array_host::realloc(
                (*commands).items.cast(),
                capacity * size_of::<Command>(),
            )
            .cast();
            (*commands).capacity = capacity;
        }
        let ac = (*commands).items.add((*commands).size);
        (*commands).size += 1;
        (*ac).pattern = pat;
        (*ac).id = id;
        if !command.is_null() {
            (*ac).command =
                super::execution::duplicate_bytes(CStr::from_ptr(command.cast()).to_bytes());
            // Repeated deletion can reach callback_free after clearing command.
            // The inactive callback must carry a defined NONE value in Rust storage.
            (*ac).callback = Callback {
                data: CallbackPayload {
                    pointer: ptr::null_mut(),
                },
                kind: 0,
            };
        } else {
            (*ac).command = ptr::null_mut();
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_copy(
                ptr::addr_of_mut!((*ac).callback),
                callback,
            );
        }
        (*ac).script = *SCRIPT;
        let stack = &*STACK;
        let item = stack.data.add((stack.len - 1) as usize * STACK_ITEM);
        (*ac).script.line += *field::<i32>(item.cast(), STACK_LINE);
        super::retired::nlua_set_sctx(ptr::addr_of_mut!((*ac).script));
        (*ac).once = once;
        (*ac).nested = nested;
        (*ac).desc = if desc.is_null() {
            ptr::null_mut()
        } else {
            super::execution::duplicate_bytes(CStr::from_ptr(desc.cast()).to_bytes())
        };
        1
    }
}
#[allow(clippy::too_many_arguments)]
fn event(
    event: i32,
    mut text: *const u8,
    once: bool,
    nested: i32,
    command: *const u8,
    del: bool,
    group: i32,
) -> i32 {
    // SAFETY: Caller upholds the Neovim `autocmd` event-modify C ABI and main-thread invariants.
    unsafe {
        debug_assert!(*text != 0 || del);
        let adding = *command != 0;
        let findgroup = resolve_group(group, crate::autocmd::groups::current_group());
        if *text == 0 && del {
            registry::reovim_autocmd_delete_group_event(event, findgroup, ptr::null());
            return 1;
        }
        let mut length = pattern_span(text, &mut text) as i32;
        let mut normalized = [0u8; 25];
        while length != 0 {
            let end = text.add(length as usize);
            if local_pattern(text, length) {
                let pat_slice = if length > 0 {
                    core::slice::from_raw_parts(text, length as usize)
                } else {
                    &[]
                };
                let number = local_number(pat_slice);
                normalize(&mut normalized, pat_slice, number);
                text = normalized.as_ptr();
                length = string_len(text) as i32;
            }
            if del {
                debug_assert!(*text != 0);
                let commands = crate::autocmd::registry::COMMANDS.add(event as usize);
                let target_bytes = core::slice::from_raw_parts(text, length as usize);
                let mut i = 0;
                while i < (*commands).size {
                    let ac = (*commands).items.add(i);
                    let pat = (*ac).pattern;
                    if !pat.is_null() {
                        let pat_bytes =
                            core::slice::from_raw_parts((*pat).pattern, (*pat).len as usize);
                        if matches_pattern_entry((*pat).group, pat_bytes, findgroup, target_bytes) {
                            registry::release(&mut *ac);
                        }
                    }
                    i += 1;
                }
            }
            if adding {
                let mut callback = Callback {
                    data: CallbackPayload {
                        pointer: ptr::null_mut(),
                    },
                    kind: 0,
                };
                // Native deliberately ignores registration failure in this command controller.
                register(
                    0,
                    event,
                    text,
                    length,
                    group,
                    once,
                    nested != 0,
                    ptr::null(),
                    command,
                    &mut callback,
                );
            }
            length = pattern_span(end, &mut text) as i32;
        }
        registry::cleanup();
        1
    }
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
    register(
        args.id,
        args.event,
        args.text,
        args.length,
        args.group,
        args.once,
        args.nested,
        args.desc,
        args.command,
        args.callback,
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
    event(event_number, text, once, nested, command, del, group)
}
pub(super) fn reovim_autocmd_all_events(
    text: *const u8,
    once: bool,
    nested: i32,
    command: *const u8,
    del: bool,
    group: i32,
) {
    for e in 0..crate::autocmd::registry::COUNT {
        if event(e, text, once, nested, command, del, group) == 0 {
            return;
        }
    }
}
pub(super) fn reovim_autocmd_delete_event(group: i32, event_number: i32, text: *const u8) -> i32 {
    event(
        event_number,
        text,
        false,
        0,
        c"".as_ptr().cast(),
        true,
        group,
    )
}
pub fn reovim_autocmd_remove_buffer(buffer: *mut c_void, _h: *const c_void) {
    // SAFETY: Caller passes a valid `buf_T` pointer on the main thread while `ACTIVE` and `COMMANDS` are live.
    unsafe {
        let mut active = *ACTIVE;
        let bnum = *field::<i32>(buffer, super::BUFFER_NUMBER);
        while !active.is_null() {
            if (*active).buffer == bnum {
                (*active).buffer = 0;
            }
            active = (*active).next;
        }
        for e in 0..crate::autocmd::registry::COUNT {
            let commands = crate::autocmd::registry::COMMANDS.add(e as usize);
            let mut i = 0;
            while i < (*commands).size {
                let ac = (*commands).items.add(i);
                let pat = (*ac).pattern;
                if !pat.is_null() && (*pat).buffer == bnum {
                    registry::release(&mut *ac);
                    if *VERBOSE >= 6 {
                        super::retired::verbose_enter();
                        crate::message::smsg_fmt(
                            0,
                            c"auto-removing autocommand: %s <buffer=%d>".as_ptr().cast(),
                            &[
                                crate::message::FormatArg::Str(
                                    (*super::NAMES.add(e as usize)).name,
                                ),
                                crate::message::FormatArg::Signed(i64::from(bnum)),
                            ],
                        );
                        super::retired::verbose_leave();
                    }
                }
                i += 1;
            }
        }
    }
    registry::cleanup();
}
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
/// `last_mode`
pub(crate) const MODE: *mut u8 = crate::startup::globals_retired::last_mode.get().cast();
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
/// `&last_cursormoved`
pub(crate) const LAST_CURSOR: *mut Position = crate::startup::globals_retired::last_cursormoved
    .get()
    .cast();
/// `offsetof(win_T, w_cursor)`
pub(crate) const CURSOR: usize = 136;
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
pub(crate) const NEXT_TAB: usize = 8;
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
