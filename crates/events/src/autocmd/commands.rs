//! Ex command parsing, listing and completion retain Native message semantics.
use super::{
    field, flag, groups, is_buflocal_pattern, local_number, normalize, parse_event, registry, white,
};
use crate::event::multiqueue::{self, Queue};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

/// Formats an autocommand handler description (`"<handler> [<desc>]"` or `" [<desc>]"`)
/// into a NUL-terminated fixed buffer, matching `snprintf(buf, 100, ...)` truncation at 99 bytes.
pub(crate) fn format_handler_desc(
    handler: Option<&[u8]>,
    desc: &[u8],
    dest: &mut [u8; 101],
) -> usize {
    let mut len = 0usize;
    let cap = 99usize;
    let mut push = |bytes: &[u8]| {
        let n = bytes.len().min(cap - len);
        dest[len..len + n].copy_from_slice(&bytes[..n]);
        len += n;
    };
    if let Some(h) = handler {
        push(h);
    }
    push(b" [");
    push(desc);
    push(b"]");
    dest[len] = 0;
    len
}

/// Checks whether a stored autocmd entry matches the `:autocmd` listing filter.
#[inline]
pub(crate) fn matches_show_filter(
    filter_group: i32,
    entry_group: i32,
    filter_pat: &[u8],
    entry_pat: &[u8],
) -> bool {
    (filter_group == -3 || entry_group == filter_group)
        && (filter_pat.is_empty() || entry_pat == filter_pat)
}

/// Scans an autocommand pattern token, stopping at unescaped whitespace.
/// Returns `(end_offset, needs_env_expand)`.
pub(crate) fn scan_pattern_token(input: &[u8]) -> (usize, bool) {
    let mut i = 0;
    let mut expand = false;
    while i < input.len() && (!white(input[i]) || (i > 0 && input[i - 1] == b'\\')) {
        expand |= input[i] == b'$' || input[i] == b'~';
        i += 1;
    }
    (i, expand)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CompletionTarget {
    Events {
        include_groups: bool,
        pattern_offset: usize,
    },
    Command {
        offset: usize,
    },
    FilesOrNothing {
        context: i32,
    },
}

/// Pure Safe Rust scanner for `:autocmd` / `:doautocmd` completion context after the optional group.
pub(crate) fn scan_completion_tail(
    input: &[u8],
    has_group: bool,
    doautocmd: bool,
) -> CompletionTarget {
    let mut pat_start = 0;
    let mut p = 0;
    while p < input.len() && !white(input[p]) {
        if input[p] == b',' {
            pat_start = p + 1;
        }
        p += 1;
    }
    if p == input.len() {
        return CompletionTarget::Events {
            include_groups: !has_group,
            pattern_offset: pat_start,
        };
    }
    while p < input.len() && white(input[p]) {
        p += 1;
    }
    while p < input.len() && (!white(input[p]) || (p > 0 && input[p - 1] == b'\\')) {
        p += 1;
    }
    if p < input.len() {
        return CompletionTarget::Command { offset: p };
    }
    CompletionTarget::FilesOrNothing {
        context: if doautocmd { CONTEXTS[1] } else { CONTEXTS[2] },
    }
}
fn show(group: i32, event: i32, text: &[u8]) {
    if !(0..crate::autocmd::registry::COUNT).contains(&event) {
        return;
    }
    let mut rest = text;
    let mut span: &[u8] = &[];
    if !rest.is_empty() {
        let (off, len) = reovim_base::text::autocmd_pattern_span_bytes(rest);
        if len == 0 {
            return;
        }
        span = &rest[off..off + len];
        rest = &rest[off + len..];
    }
    // SAFETY: `event` is within `0..COUNT` and `COMMANDS` / `Command` entries are editor-owned on the main thread.
    unsafe {
        let commands = crate::autocmd::registry::COMMANDS.add(event as usize);
        if (*commands).size == 0 {
            return;
        }
        let mut normalized = [0u8; 25];
        let mut last_group = -2;
        loop {
            let mut last_pattern = ptr::null_mut();
            let filter_pat = if is_buflocal_pattern(span) {
                normalize(&mut normalized, span, local_number(span));
                CStr::from_bytes_until_nul(&normalized).map_or(&[][..], CStr::to_bytes)
            } else {
                span
            };
            let mut i = 0;
            while i < (*commands).size {
                let ac = (*commands).items.add(i);
                i += 1;
                if (*ac).pattern.is_null() {
                    continue;
                }
                let entry_pat = core::slice::from_raw_parts(
                    (*(*ac).pattern).pattern,
                    (*(*ac).pattern).len as usize,
                );
                if !matches_show_filter(group, (*(*ac).pattern).group, filter_pat, entry_pat) {
                    continue;
                }
                if (*(*ac).pattern).group != last_group {
                    last_group = (*(*ac).pattern).group;
                    let name = groups::name(last_group);
                    if *INTERRUPTED {
                        return;
                    }
                    super::retired::reovim_autocmd_command_message(5, None, 0);
                    if *INTERRUPTED {
                        return;
                    }
                    if (*(*ac).pattern).group != -1 {
                        if name.is_null() {
                            let deleted = groups::deleted();
                            super::retired::reovim_autocmd_command_message(
                                6,
                                (!deleted.is_null()).then(|| CStr::from_ptr(deleted.cast())),
                                HIGHLIGHTS[0],
                            );
                        } else {
                            super::retired::reovim_autocmd_command_message(
                                6,
                                Some(CStr::from_ptr(name.cast())),
                                HIGHLIGHTS[1],
                            );
                        }
                        super::retired::reovim_autocmd_command_message(2, Some(c"  "), 0);
                    }
                    let ev_name = (*super::NAMES.add(event as usize)).name;
                    super::retired::reovim_autocmd_command_message(
                        6,
                        (!ev_name.is_null()).then(|| CStr::from_ptr(ev_name.cast())),
                        HIGHLIGHTS[1],
                    );
                }
                if last_pattern != (*ac).pattern {
                    last_pattern = (*ac).pattern;
                    super::retired::reovim_autocmd_command_message(5, None, 0);
                    if *INTERRUPTED {
                        return;
                    }
                    super::retired::reovim_autocmd_command_message(7, None, 4);
                    let pat_ptr = (*(*ac).pattern).pattern;
                    super::retired::reovim_autocmd_command_message(
                        8,
                        (!pat_ptr.is_null()).then(|| CStr::from_ptr(pat_ptr.cast())),
                        0,
                    );
                }
                if *INTERRUPTED {
                    return;
                }
                if reovim_base::editor_globals::msg_col() >= 14 {
                    super::retired::reovim_autocmd_command_message(5, None, 0);
                }
                super::retired::reovim_autocmd_command_message(7, None, 14);
                if *INTERRUPTED {
                    return;
                }
                let handler = registry::reovim_autocmd_handler_string(ac, ptr::null());
                let handler_cstr = (!handler.is_null()).then(|| CStr::from_ptr(handler.cast()));
                if !(*ac).desc.is_null() {
                    let desc_bytes = CStr::from_ptr((*ac).desc.cast()).to_bytes();
                    let mut msg = [0u8; 101];
                    if !(*ac).command.is_null() {
                        let handler_bytes = CStr::from_ptr(handler.cast()).to_bytes();
                        format_handler_desc(Some(handler_bytes), desc_bytes, &mut msg);
                    } else {
                        super::retired::reovim_autocmd_command_message(
                            6,
                            handler_cstr,
                            HIGHLIGHTS[2],
                        );
                        format_handler_desc(None, desc_bytes, &mut msg);
                    }
                    super::retired::reovim_autocmd_command_message(
                        8,
                        CStr::from_bytes_until_nul(&msg).ok(),
                        0,
                    );
                } else if !(*ac).command.is_null() {
                    super::retired::reovim_autocmd_command_message(8, handler_cstr, 0);
                } else {
                    super::retired::reovim_autocmd_command_message(6, handler_cstr, HIGHLIGHTS[2]);
                }
                reovim_base::array_host::free(handler.cast());
                if *VERBOSE > 0 {
                    super::retired::last_set_msg((*ac).script);
                }
                if *INTERRUPTED {
                    return;
                }
            }
            let (off, next_len) = reovim_base::text::autocmd_pattern_span_bytes(rest);
            if next_len == 0 {
                break;
            }
            span = &rest[off..off + next_len];
            rest = &rest[off + next_len..];
        }
    }
}
fn show_all(group: i32, text: &[u8]) {
    for e in 0..crate::autocmd::registry::COUNT {
        // SAFETY: `e` is in `0..COUNT` and `COMMANDS` points to the static `[Commands; COUNT]` array.
        let has_cmds = unsafe { (*crate::autocmd::registry::COMMANDS.add(e as usize)).size != 0 };
        if has_cmds {
            show(group, e, text);
        }
    }
}
fn group(arg: &CStr, delete: bool) {
    let bytes = arg.to_bytes();
    if delete {
        if bytes.is_empty() {
            super::retired::reovim_autocmd_command_message(10, None, 0);
        } else {
            groups::delete_group(Some(arg), true);
        }
    } else if bytes.eq_ignore_ascii_case(b"end") {
        groups::set_current_group(-1);
    } else if !bytes.is_empty() {
        groups::set_current_group(groups::add_bytes(bytes));
    } else {
        super::retired::reovim_autocmd_command_message(0, None, 0);
        super::retired::reovim_autocmd_command_message(1, None, 0);
        for display_name in groups::list_display_names() {
            super::retired::reovim_autocmd_command_message(
                2,
                CStr::from_bytes_with_nul(&display_name).ok(),
                0,
            );
            super::retired::reovim_autocmd_command_message(2, Some(c"  "), 0);
        }
        super::retired::reovim_autocmd_command_message(3, None, 0);
        super::retired::reovim_autocmd_command_message(4, None, 0);
    }
}
unsafe fn command(eap: *mut c_void, mut arg: *mut u8, force: i32) {
    // SAFETY: Caller guarantees `eap` is a valid `exarg_T` and `arg` is a mutable NUL-terminated C string.
    unsafe {
        let mut environment = ptr::null_mut::<u8>();
        let mut need_free = false;
        let mut once = false;
        let mut nested = false;
        let group;
        if *arg == b'|' {
            *field::<*mut u8>(eap, NEXT_COMMAND) = arg.add(1);
            arg = c"".as_ptr().cast_mut().cast();
            group = -3;
        } else {
            group = groups::reovim_autocmd_argument_group(&mut arg, ptr::null());
        }
        let mut pattern = groups::reovim_autocmd_event_skip(arg, group != -3, ptr::null());
        if pattern.is_null() {
            return;
        }
        pattern = crate::text::reovim_text_skipwhite(pattern);
        let mut cmd;
        if *pattern == b'|' {
            *field::<*mut u8>(eap, NEXT_COMMAND) = pattern.add(1);
            pattern = c"".as_ptr().cast_mut().cast();
            cmd = pattern;
        } else {
            let pat_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
            let (end_off, expand) = scan_pattern_token(pat_bytes);
            cmd = pattern.add(end_off);
            if *cmd != 0 {
                *cmd = 0;
                cmd = cmd.add(1);
            }
            if expand {
                let saved = if SHELLSLASH.is_null() {
                    0
                } else {
                    let old = *SHELLSLASH;
                    *SHELLSLASH = 1;
                    old
                };
                environment = super::retired::expand_env_save(pattern);
                if !SHELLSLASH.is_null() {
                    *SHELLSLASH = saved;
                }
                if !environment.is_null() {
                    pattern = environment;
                }
            }
            cmd = crate::text::reovim_text_skipwhite(cmd);
            let mut invalid = false;
            for _ in 0..2 {
                if *cmd == 0 {
                    continue;
                }
                invalid |= flag(&mut once, &mut cmd, c"++once");
                invalid |= flag(&mut nested, &mut cmd, c"++nested");
                invalid |= flag(&mut nested, &mut cmd, c"nested");
            }
            if invalid {
                return;
            }
            if *cmd != 0 {
                cmd = super::retired::expand_sfile(cmd);
                if cmd.is_null() {
                    return;
                }
                need_free = true;
            }
        }
        if force == 0 && *cmd == 0 {
            super::retired::reovim_autocmd_command_message(1, None, 0);
            super::retired::reovim_autocmd_command_message(9, None, 0);
            let pat_bytes = CStr::from_ptr(pattern.cast()).to_bytes();
            if *arg == b'*' || *arg == b'|' || *arg == 0 {
                show_all(group, pat_bytes);
            } else {
                let (event, _) = parse_event(CStr::from_ptr(arg.cast()).to_bytes());
                debug_assert!(event < super::COUNT);
                show(group, event, pat_bytes);
            }
        } else if *arg == b'*' || *arg == 0 || *arg == b'|' {
            if *cmd != 0 {
                super::retired::reovim_autocmd_command_message(11, None, 0);
            } else {
                super::registration::reovim_autocmd_all_events(
                    pattern,
                    once,
                    i32::from(nested),
                    cmd,
                    force != 0,
                    group,
                    ptr::null(),
                );
            }
        } else {
            while *arg != 0 && *arg != b'|' && !white(*arg) {
                let (event, next) = parse_event(CStr::from_ptr(arg.cast()).to_bytes());
                arg = arg.add(next);
                debug_assert!(event < super::COUNT);
                if super::registration::reovim_autocmd_event_modify(
                    event,
                    pattern,
                    once,
                    i32::from(nested),
                    cmd,
                    force != 0,
                    group,
                    ptr::null(),
                ) == 0
                {
                    break;
                }
            }
        }
        if need_free {
            reovim_base::array_host::free(cmd.cast());
        }
        reovim_base::array_host::free(environment.cast());
    }
}
unsafe fn context(xp: *mut c_void, mut arg: *mut u8, doautocmd: bool) -> *mut u8 {
    // SAFETY: Caller guarantees `xp` is a valid `expand_T` and `arg` is a mutable NUL-terminated C string.
    unsafe {
        groups::set_include_groups(false);
        let p = arg;
        let mut group = groups::reovim_autocmd_argument_group(&mut arg, ptr::null());
        if *arg == 0 && group != -3 && !white(*arg.sub(1)) {
            arg = p;
            group = -3;
        }
        let tail = CStr::from_ptr(arg.cast()).to_bytes();
        match scan_completion_tail(tail, group != -3, doautocmd) {
            CompletionTarget::Events {
                include_groups,
                pattern_offset,
            } => {
                if include_groups {
                    groups::set_include_groups(true);
                }
                *field::<i32>(xp, CONTEXT) = CONTEXTS[0];
                *field::<*mut u8>(xp, PATTERN) = arg.add(pattern_offset);
                ptr::null_mut()
            }
            CompletionTarget::Command { offset } => arg.add(offset),
            CompletionTarget::FilesOrNothing { context } => {
                *field::<i32>(xp, CONTEXT) = context;
                ptr::null_mut()
            }
        }
    }
}
macro_rules! export {($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:expr)=>{
/// # Safety
/// Host and mutable Native argument/expand storage follow original command contracts.
pub unsafe fn $name($($arg:$ty,)*_h:*const c_void)->$ret {unsafe{($body)()}}
};}
export!(reovim_autocmd_show_event,(group:i32,event:i32,text:*const u8)->(),||show(group,event,CStr::from_ptr(text.cast()).to_bytes()));
export!(reovim_autocmd_show_all,(group:i32,text:*const u8)->(),||show_all(group,CStr::from_ptr(text.cast()).to_bytes()));
export!(reovim_autocmd_group_command,(arg:*mut u8,delete:bool)->(),||group(CStr::from_ptr(arg.cast()),delete));
export!(reovim_autocmd_command,(eap:*mut c_void,arg:*mut u8,force:i32)->(),||command(eap,arg,force));
export!(reovim_autocmd_context,(xp:*mut c_void,arg:*mut u8,doautocmd:bool)->*mut u8,||context(xp,arg,doautocmd));
export!(reovim_autocmd_queue_init,()->(),||{*DEFERRED=multiqueue::reovim_multiqueue_new_child(*PARENT);});
export!(reovim_autocmd_queue_free,()->(),||{multiqueue::reovim_multiqueue_free(*DEFERRED);});

// Compile-time values that replaced `CommandHost` fields (batch 21 h2). Each doc comment is the
// C initializer expression of the removed field in the retired `autocmd.c`.
/// `&got_int`
pub(crate) const INTERRUPTED: *const bool = crate::startup::globals_retired::got_int
    .get()
    .cast_const()
    .cast();
/// `&p_verbose`
pub(crate) const VERBOSE: *const i64 = crate::startup::globals_retired::p_verbose
    .get()
    .cast_const()
    .cast();
/// `{HLF_E, HLF_T, HLF_8}`
pub(crate) const HIGHLIGHTS: [i32; 3] = [6, 23, 1];
/// `{EXPAND_EVENTS, EXPAND_FILES, EXPAND_NOTHING}`
pub(crate) const CONTEXTS: [i32; 3] = [10, 2, 0];
/// `offsetof(exarg_T, nextcmd)`
pub(crate) const NEXT_COMMAND: usize = 32;
/// `offsetof(expand_T, xp_context)`
pub(crate) const CONTEXT: usize = 8;
/// `offsetof(expand_T, xp_pattern)`
pub(crate) const PATTERN: usize = 0;
/// `&reovim_allocation_host`
/// `&main_loop.events`
pub(crate) const PARENT: *const *mut Queue = crate::startup::globals_retired::main_loop
    .get()
    .cast_const()
    .wrapping_byte_add(crate::autocmd::retired::LOOP_EVENTS)
    .cast();
/// `&deferred_events`
pub(crate) const DEFERRED: *mut *mut Queue = crate::startup::globals_retired::deferred_events
    .get()
    .cast();
/// `&p_ssl` with `BACKSLASH_IN_FILENAME` (MSWIN), else `NULL`.
#[cfg(windows)]
pub(crate) const SHELLSLASH: *mut i32 = crate::autocmd::retired::p_ssl.get();
/// `&p_ssl` with `BACKSLASH_IN_FILENAME` (MSWIN), else `NULL`.
#[cfg(not(windows))]
pub(crate) const SHELLSLASH: *mut i32 = ptr::null_mut();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_handler_desc_variants_and_truncation() {
        let mut buf = [0xAAu8; 101];
        let n = format_handler_desc(Some(b"echo hi"), b"greeting", &mut buf);
        assert_eq!(&buf[..n], b"echo hi [greeting]");
        assert_eq!(buf[n], 0);

        let n2 = format_handler_desc(None, b"lua cb", &mut buf);
        assert_eq!(&buf[..n2], b" [lua cb]");
        assert_eq!(buf[n2], 0);

        // Matches snprintf(msg, 100, ...) truncation at 99 bytes + NUL
        let long = [b'x'; 120];
        let n3 = format_handler_desc(Some(&long), b"desc", &mut buf);
        assert_eq!(n3, 99);
        assert_eq!(&buf[..99], &[b'x'; 99]);
        assert_eq!(buf[99], 0);
    }

    #[test]
    fn matches_show_filter_cases() {
        assert!(matches_show_filter(-3, 5, b"", b"*.rs"));
        assert!(matches_show_filter(5, 5, b"*.rs", b"*.rs"));
        assert!(!matches_show_filter(5, 6, b"*.rs", b"*.rs"));
        assert!(!matches_show_filter(-3, 5, b"*.rs", b"*.ts"));
    }

    #[test]
    fn scan_pattern_token_escapes_and_env() {
        assert_eq!(scan_pattern_token(b"*.rs echo hi"), (4, false));
        assert_eq!(scan_pattern_token(b"foo\\ bar.rs echo"), (11, false));
        assert_eq!(scan_pattern_token(b"$HOME/*.rs echo"), (10, true));
        assert_eq!(scan_pattern_token(b"~/notes/*.md"), (12, true));
        assert_eq!(scan_pattern_token(b""), (0, false));
    }

    #[test]
    fn scan_completion_tail_all_phases() {
        // Still typing event name (no whitespace yet)
        assert_eq!(
            scan_completion_tail(b"BufRead,BufW", false, false),
            CompletionTarget::Events {
                include_groups: true,
                pattern_offset: 8,
            }
        );
        // Group already parsed -> do not include groups in completion
        assert_eq!(
            scan_completion_tail(b"BufRead", true, false),
            CompletionTarget::Events {
                include_groups: false,
                pattern_offset: 0,
            }
        );
        // Past event + whitespace + pattern (no trailing whitespace) -> Files or Nothing
        assert_eq!(
            scan_completion_tail(b"BufRead *.rs", false, true),
            CompletionTarget::FilesOrNothing {
                context: CONTEXTS[1],
            }
        );
        assert_eq!(
            scan_completion_tail(b"BufRead *.rs", false, false),
            CompletionTarget::FilesOrNothing {
                context: CONTEXTS[2],
            }
        );
        // Escaped space inside pattern stays in pattern phase
        assert_eq!(
            scan_completion_tail(b"BufRead foo\\ bar", false, true),
            CompletionTarget::FilesOrNothing {
                context: CONTEXTS[1],
            }
        );
        // Space after pattern -> command completion at that offset
        assert_eq!(
            scan_completion_tail(b"BufRead *.rs echo", false, false),
            CompletionTarget::Command { offset: 12 }
        );
    }
}
