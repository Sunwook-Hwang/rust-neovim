//! Active iterator and callback payloads preserve vector reallocation and oneshot ordering.
use super::{
    registration::{ActiveCommand, FastPatternKind},
    registry,
};
use crate::{
    script::api_object::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair, ApiString},
    value::abi_types::{Command, Pattern},
    value::{Callback, TypedPayload, Value, abi_types::ScriptContext},
};
use core::{
    ffi::{CStr, c_void},
    ops::ControlFlow,
    ptr,
};
use reovim_base::{editor_globals::SharedCStr, typed_refs::LiveBuffer};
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
        let entry = &super::retired::EVENT_NAMES[event as usize];
        ApiString {
            data: entry.name.cast_mut(),
            size: entry.length,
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
struct CallbackSnapshot {
    pattern: *mut crate::value::abi_types::Pattern,
    id: i64,
    call: SnapshotCall,
}
/// What the autocommand calls. A function is held by a reference of its own, because the
/// autocommand can delete itself; a script reference is looked up by its number.
enum SnapshotCall {
    Script(crate::script::ScriptEngine, i32),
    Function(Callback),
}
impl Drop for CallbackSnapshot {
    fn drop(&mut self) {
        if let SnapshotCall::Function(held) = &mut self.call {
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_free(held);
        }
    }
}
fn callback_snapshot(ac: &Command) -> CallbackSnapshot {
    let call = match ac.callback.script() {
        Some((engine, id)) => SnapshotCall::Script(engine, id),
        None => SnapshotCall::Function(crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_copy(
            &ac.callback,
        )),
    };
    CallbackSnapshot {
        pattern: ac.pattern,
        id: ac.id,
        call,
    }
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
/// Allocates a NUL-terminated copy of `bytes` in editor array-host memory.
pub(super) fn duplicate_bytes(bytes: &[u8]) -> *mut u8 {
    // SAFETY: `alloc(bytes.len() + 1)` returns a valid writable buffer of `bytes.len() + 1` bytes.
    unsafe {
        let p = reovim_base::array_host::alloc(bytes.len() + 1).cast::<u8>();
        ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        *p.add(bytes.len()) = 0;
        p
    }
}
pub(super) fn duplicate(text: Option<&CStr>) -> *mut u8 {
    duplicate_with_size(text).0
}
pub(super) fn duplicate_with_size(text: Option<&CStr>) -> (*mut u8, usize) {
    match text {
        None => (ptr::null_mut(), 0),
        Some(s) => {
            let bytes = s.to_bytes();
            (duplicate_bytes(bytes), bytes.len() + 1)
        }
    }
}
#[repr(C)]
struct EstackEntry {
    lnum: i32,
    _pad: u32,
    name: *mut u8,
    etype: i32,
    _pad2: u32,
    info: *mut ActiveCommand,
}

const _: () = {
    assert!(core::mem::size_of::<EstackEntry>() == crate::autocmd::registration::STACK_ITEM);
    assert!(core::mem::offset_of!(EstackEntry, name) == STACK_NAME);
    assert!(core::mem::offset_of!(EstackEntry, info) == STACK_INFO);
};

fn with_stack_entry<R>(f: impl FnOnce(&mut EstackEntry) -> R) -> R {
    // SAFETY: Main-thread autocmd execution always has an active `estack` frame.
    let entry = unsafe {
        let stack = &*crate::autocmd::registration::STACK;
        assert!(stack.len > 0);
        &mut *stack.data.cast::<EstackEntry>().add(stack.len as usize - 1)
    };
    f(entry)
}
#[inline]
fn match_pattern(
    pat: &mut Pattern,
    pat_bytes: &[u8],
    fname: Option<&CStr>,
    short: Option<&CStr>,
    tail: Option<&CStr>,
) -> bool {
    let ic = reovim_base::live_state::file_ignore_case();
    let whole_path = pat.allow_dirs > 0;
    if pat.allow_dirs < 0 {
        let Some(tail) = tail else {
            return false;
        };
        if let Some(fast_kind) = FastPatternKind::from_allow_dirs(pat.allow_dirs)
            && let Some(matched) = match_fast_pattern(fast_kind, pat_bytes, tail.to_bytes(), ic)
        {
            return matched;
        }
        if pat.regex.is_none() {
            pat.regex = super::registration::intern_or_compile_regex(pat_bytes)
                .map(|(regex, _)| super::registration::hold_regex(regex));
        }
    }
    let Some(regex) = pat.regex else {
        return false;
    };
    super::registration::REGEX_EXECS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    let matches = |path: Option<&CStr>| {
        path.is_some_and(|path| super::registration::regex_matches(regex, path, ic))
    };
    if whole_path {
        matches(fname) || matches(short)
    } else {
        matches(tail)
    }
}

/// Clears the current entry's borrowed name and drops the reference it held
/// on `(*apc).last_pattern`.
pub(super) fn release_stack_name(apc: &ActiveCommand) {
    let had_name = with_stack_entry(|entry| {
        if entry.name.is_null() {
            false
        } else {
            entry.name = ptr::null_mut();
            true
        }
    });
    if had_name {
        crate::autocmd::registry::unref_pattern(apc.last_pattern);
    }
}

/// Estack names formatted for matched patterns (RS-127 test hook).
pub(crate) static NAME_BUILDS: core::sync::atomic::AtomicU64 =
    core::sync::atomic::AtomicU64::new(0);

pub(super) fn next(apc: &mut ActiveCommand) {
    // SAFETY: Main-thread autocmd execution with live `ActiveCommand` and `COMMANDS` table.
    unsafe {
        let fname = super::groups::opt_cstr(apc.filename);
        let short = super::groups::opt_cstr(apc.shortname);
        let tail = super::groups::opt_cstr(apc.tail);
        let found = registry::with_event_commands(apc.event, |commands| {
            debug_assert!(apc.size <= commands.len());
            let mut i = apc.index;
            while i < apc.size && !reovim_base::editor_globals::got_int() {
                let pat = commands[i].pattern;
                if pat.is_null() {
                    i += 1;
                    continue;
                }
                if pat != apc.last_pattern {
                    if apc.group != -3 && apc.group != (*pat).group {
                        i += 1;
                        continue;
                    }
                    let matches = if (*pat).buffer == 0 {
                        let pat_bytes =
                            core::slice::from_raw_parts((*pat).pattern, (*pat).len as usize);
                        match_pattern(&mut *pat, pat_bytes, fname, short, tail)
                    } else {
                        (*pat).buffer == apc.buffer
                    };
                    if !matches {
                        i += 1;
                        continue;
                    }
                    if (*pat).name.is_null() {
                        let name_bytes = event_name_bytes(apc.event);
                        let format = super::retired::reovim_autocmd_translate(
                            c"%s Autocommands for \"%s\"".as_ptr().cast(),
                        );
                        let fmt_bytes = CStr::from_ptr(format.cast()).to_bytes();
                        let pat_bytes =
                            core::slice::from_raw_parts((*pat).pattern, (*pat).len as usize);
                        let size = fmt_bytes.len() + name_bytes.len() + pat_bytes.len() + 1;
                        let mut buf = vec![0u8; size];
                        let written =
                            format_two_str_template(fmt_bytes, name_bytes, pat_bytes, &mut buf);
                        NAME_BUILDS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                        (*pat).name = duplicate_bytes(&buf[..written]);
                    }
                    let text = (*pat).name;
                    if reovim_base::option_values::VERBOSE.get() >= 8 {
                        super::retired::reovim_autocmd_execution_verbose(0, None);
                        super::retired::reovim_autocmd_execution_verbose(
                            1,
                            super::groups::opt_cstr(text),
                        );
                        super::retired::reovim_autocmd_execution_verbose(2, None);
                    }
                    // The entry borrows the pattern's name and holds a reference
                    // on it, so deleting the autocmd mid-fire cannot free it.
                    (*pat).refs += 1;
                    let had_old = with_stack_entry(|entry| {
                        let had_old = !entry.name.is_null();
                        entry.name = text;
                        entry.info = apc;
                        had_old
                    });
                    if had_old {
                        crate::autocmd::registry::unref_pattern(apc.last_pattern);
                    }
                }
                apc.last_pattern = pat;
                apc.index = i;
                super::retired::line_breakcheck();
                return true;
            }
            false
        });
        if found {
            return;
        }
        release_stack_name(apc);
        with_stack_entry(|entry| entry.info = ptr::null_mut());
        apc.last_pattern = ptr::null_mut();
        apc.index = usize::MAX;
    }
}
fn callback(ac: &mut CallbackSnapshot, apc: &ActiveCommand) -> bool {
    // SAFETY: `ac.pattern` and `apc` are live on the main editor thread.
    unsafe {
        if let SnapshotCall::Script(engine, id) = ac.call {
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
            put(c"id", integer(ac.id));
            put(
                c"event",
                ApiObject {
                    kind: 4,
                    data: ApiData {
                        string: event_string(apc.event),
                    },
                },
            );
            let orig_cstr = super::groups::opt_cstr(apc.original_file);
            let matched = reovim_base::editor_globals::AUTOCMD_MATCH.get();
            let match_cstr = matched.as_ref().map(SharedCStr::as_c_str);
            put(c"file", string(orig_cstr));
            put(c"match", string(match_cstr));
            put(
                c"buf",
                integer(reovim_base::editor_globals::autocmd_bufnr() as i64),
            );
            if !apc.data.is_null() {
                put(c"data", *apc.data);
            }
            match callback_group_action((*ac.pattern).group) {
                CallbackGroupAction::Abort => std::process::abort(),
                CallbackGroupAction::Omit => {}
                CallbackGroupAction::Include(g) => put(c"group", integer(g)),
            }
            let mut arg = ApiObject {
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
                return script_callback(id, table);
            }
            let result = super::retired::nlua_call_ref(
                id,
                ptr::null(),
                ApiArray {
                    size: 1,
                    capacity: 1,
                    items: &mut arg,
                },
                1,
                ptr::null_mut(),
                ptr::null_mut(),
            );
            result.kind == 1 && result.data.boolean
        } else if let SnapshotCall::Function(cb) = &mut ac.call {
            let mut args = Value::new(TypedPayload::Unknown);
            let mut ret = args;
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(cb, 0, &mut args, &mut ret);
            false
        } else {
            false
        }
    }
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
fn write_current_sctx(sctx: ScriptContext) {
    const _: () = {
        assert!(core::mem::offset_of!(ScriptContext, id) == 0);
        assert!(core::mem::offset_of!(ScriptContext, sequence) == 4);
        assert!(core::mem::offset_of!(ScriptContext, line) == 8);
        assert!(core::mem::offset_of!(ScriptContext, channel) == 16);
        assert!(core::mem::size_of::<ScriptContext>() == 24);
    };
    let slot = &reovim_base::globals_retired::current_sctx;
    slot.set_int(0, sctx.id);
    slot.set_int(4, sctx.sequence);
    slot.set_int(8, sctx.line);
    slot.set_long(16, sctx.channel as i64);
}
fn getnext(apc: &mut ActiveCommand) -> *mut u8 {
    next(apc);
    if apc.last_pattern.is_null() {
        return ptr::null_mut();
    }
    enum Action {
        Command(*mut u8),
        Callback {
            initial_oneshot: bool,
            copy: CallbackSnapshot,
        },
    }
    let action = registry::with_event_commands_mut(apc.event, |commands| {
        debug_assert!(apc.index < commands.len());
        let ac = &mut commands[apc.index];
        debug_assert!(!ac.pattern.is_null());
        let oneshot = ac.once;
        if reovim_base::option_values::VERBOSE.get() >= 9 {
            super::retired::reovim_autocmd_execution_verbose(3, None);
            let text = registry::handler_text(ac);
            super::retired::reovim_autocmd_execution_verbose(4, Some(&text));
            super::retired::reovim_autocmd_execution_verbose(5, None);
        }
        super::retired::set_nested(ac.nested);
        write_current_sctx(ac.script);
        apc.script = ac.script;
        if !ac.command.is_null() {
            let cmd = duplicate(super::groups::opt_cstr(ac.command));
            if oneshot {
                registry::release(ac);
            }
            Action::Command(cmd)
        } else {
            // Callback may grow the vector. Copy its live owner and reacquire the slot afterwards.
            let copy = callback_snapshot(ac);
            if oneshot {
                ac.pattern = ptr::null_mut();
            }
            Action::Callback {
                initial_oneshot: oneshot,
                copy,
            }
        }
    });
    let result = match action {
        Action::Command(cmd) => cmd,
        Action::Callback {
            initial_oneshot,
            mut copy,
        } => {
            let remove = callback(&mut copy, apc);
            if initial_oneshot || remove {
                registry::with_event_commands_mut(apc.event, |commands| {
                    let ac = &mut commands[apc.index];
                    if initial_oneshot {
                        ac.pattern = copy.pattern;
                    }
                    registry::release(ac);
                });
            }
            duplicate_bytes(&[])
        }
    };
    if apc.index < apc.size {
        apc.index += 1;
    } else {
        apc.index = usize::MAX;
    }
    result
}
fn has(event: i32, short: *mut u8, buf: *mut c_void) -> bool {
    // SAFETY: Main thread; `short` is a NUL-terminated path and `buf` is null or a live `buf_T`.
    unsafe {
        let tail = super::retired::path_tail(short);
        let fname = super::retired::FullName_save(short, false);
        if fname.is_null() {
            return false;
        }
        // BACKSLASH_IN_FILENAME: forward_slash() on a copy of the short name and on fname.
        #[cfg(windows)]
        let short = {
            let short = duplicate(super::groups::opt_cstr(short));
            super::retired::forward_slash(short);
            super::retired::forward_slash(fname);
            short
        };
        let fname_cstr = super::groups::opt_cstr(fname);
        let short_cstr = super::groups::opt_cstr(short);
        let tail_cstr = super::groups::opt_cstr(tail);
        let target_buf = LiveBuffer::from_raw(buf).map(LiveBuffer::number);
        let result = registry::visit_live_commands_mut(
            event,
            0,
            None,
            |_, _, pat, pat_bytes| {
                let matched = if pat.buffer == 0 {
                    match_pattern(pat, pat_bytes, fname_cstr, short_cstr, tail_cstr)
                } else {
                    target_buf.is_some_and(|n| pat.buffer == n)
                };
                if matched {
                    ControlFlow::Break(())
                } else {
                    ControlFlow::Continue(false)
                }
            },
            |_| ControlFlow::Continue(()),
        )
        .is_some();
        reovim_base::array_host::free(fname.cast());
        #[cfg(windows)]
        reovim_base::array_host::free(short.cast());
        result
    }
}

/// # Safety
/// `cookie` must point to a live `ActiveCommand` for the duration of the call.
pub unsafe fn reovim_autocmd_getnext(
    _c: i32,
    cookie: *mut c_void,
    _indent: i32,
    _concat: bool,
    _h: *const c_void,
) -> *mut u8 {
    // SAFETY: Caller guarantees `cookie` is a valid `ActiveCommand` pointer.
    getnext(unsafe { &mut *cookie.cast() })
}
pub fn reovim_autocmd_has_match(
    event: i32,
    short: *mut u8,
    buf: *mut c_void,
    _h: *const c_void,
) -> bool {
    has(event, short, buf)
}
pub fn reovim_autocmd_termresponse(sequence: ApiString, _h: *const c_void) {
    let mut pair = ApiPair {
        key: ApiString {
            data: c"sequence".as_ptr().cast_mut().cast(),
            size: 8,
        },
        value: ApiObject {
            kind: 4,
            data: ApiData { string: sequence },
        },
    };
    let mut data = ApiObject {
        kind: 6,
        data: ApiData {
            dict: ApiDict {
                size: 1,
                capacity: 1,
                items: &mut pair,
            },
        },
    };
    super::dispatch::apply_group(
        RESPONSE_EVENT,
        ptr::null_mut(),
        ptr::null_mut(),
        true,
        -3,
        ptr::null_mut(),
        ptr::null_mut(),
        ptr::addr_of_mut!(data).cast(),
    );
    super::retired::termresponse_changed.store(true, core::sync::atomic::Ordering::Relaxed);
}

// Compile-time values that replaced `ExecutionHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&current_sctx`
pub(crate) const SCRIPT: *mut ScriptContext =
    crate::startup::globals_retired::current_sctx.get().cast();
/// `offsetof(estack_T, es_name)`
pub(crate) const STACK_NAME: usize = 8;
/// `offsetof(estack_T, es_info)`
pub(crate) const STACK_INFO: usize = 24;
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
