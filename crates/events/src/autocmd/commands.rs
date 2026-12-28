//! Ex command parsing, listing and completion retain Native message semantics.
use super::{
    consume_flag, groups, is_buflocal_pattern, local_number, normalize, parse_event,
    registry::{self, Handler},
    white,
};
use crate::environment::expand::expand_env_owned;
use crate::event::multiqueue::Queue;
use crate::value::ex_command::ExCommand;
use core::cell::Cell;
use core::ffi::CStr;
use reovim_base::expand::Expand;
use std::borrow::Cow;
use std::ffi::CString;
use std::rc::Rc;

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
    if !registry::has_commands(event) {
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
    use super::retired::reovim_autocmd_command_message as message;
    use reovim_base::editor_globals::got_int;
    let mut normalized = [0u8; 25];
    let mut last_group = -2;
    loop {
        let mut last_pattern: Option<Rc<registry::Pattern>> = None;
        let filter_pat = if is_buflocal_pattern(span) {
            normalize(&mut normalized, span, local_number(span));
            CStr::from_bytes_until_nul(&normalized).map_or(&[][..], CStr::to_bytes)
        } else {
            span
        };
        // The more prompt runs timers and callbacks, which can define and delete autocommands: each
        // command is held while it is shown, and the next one is looked up by its place.
        let mut place = 0;
        while let Some((at, pat, ac)) = registry::next_live(event, place) {
            place = at + 1;
            if !matches_show_filter(group, pat.group, filter_pat, pat.text.as_bytes()) {
                continue;
            }
            if pat.group != last_group {
                last_group = pat.group;
                let name = groups::shown_name(last_group);
                if got_int() {
                    return;
                }
                message(5, None, 0);
                if got_int() {
                    return;
                }
                if pat.group != -1 {
                    match &name {
                        None => message(6, Some(groups::DELETED_NAME), HIGHLIGHTS[0]),
                        Some(name) => message(6, Some(name), HIGHLIGHTS[1]),
                    }
                    message(2, Some(c"  "), 0);
                }
                message(6, Some(super::event_name(event)), HIGHLIGHTS[1]);
            }
            if last_pattern
                .as_ref()
                .is_none_or(|last| !Rc::ptr_eq(last, &pat))
            {
                message(5, None, 0);
                if got_int() {
                    return;
                }
                message(7, None, 4);
                message(8, Some(&pat.text), 0);
                last_pattern = Some(pat);
            }
            if got_int() {
                return;
            }
            if reovim_base::editor_globals::msg_col() >= 14 {
                message(5, None, 0);
            }
            message(7, None, 14);
            if got_int() {
                return;
            }
            let is_command = matches!(ac.handler, Some(Handler::Command(_)));
            let handler = ac.handler.map(|handler| handler.text()).unwrap_or_default();
            if let Some(desc) = &ac.desc {
                let mut msg = [0u8; 101];
                if is_command {
                    format_handler_desc(Some(handler.as_bytes()), desc.to_bytes(), &mut msg);
                } else {
                    message(6, Some(&handler), HIGHLIGHTS[2]);
                    format_handler_desc(None, desc.to_bytes(), &mut msg);
                }
                message(8, CStr::from_bytes_until_nul(&msg).ok(), 0);
            } else if is_command {
                message(8, Some(&handler), 0);
            } else {
                message(6, Some(&handler), HIGHLIGHTS[2]);
            }
            if reovim_base::option_values::VERBOSE.get() > 0 {
                super::retired::last_set_msg(ac.script);
            }
            if got_int() {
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
fn show_all(group: i32, text: &[u8]) {
    for e in 0..crate::autocmd::registry::COUNT {
        if crate::autocmd::registry::has_commands(e) {
            show(group, e, text);
        }
    }
}
pub(crate) fn group(arg: &CStr, delete: bool) {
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
/// How many blanks `text` begins with.
fn blanks(text: &[u8]) -> usize {
    text.iter().take_while(|&&b| white(b)).count()
}
/// `pattern` with `~` and environment variables expanded, with slashes in them.
fn expand_pattern(pattern: &[u8]) -> Option<Vec<u8>> {
    let pattern = CString::new(pattern).ok()?;
    // BACKSLASH_IN_FILENAME: 'shellslash' is on meanwhile.
    #[cfg(windows)]
    // SAFETY: the option is only used by the main thread, and nobody holds a reference to it.
    let saved = unsafe { crate::autocmd::retired::p_ssl.get().replace(1) };
    let mut expanded = expand_env_owned(&pattern);
    #[cfg(windows)]
    // SAFETY: as above.
    unsafe {
        crate::autocmd::retired::p_ssl.get().write(saved);
    }
    let end = expanded.iter().position(|&b| b == 0);
    expanded.truncate(end.unwrap_or(expanded.len()));
    Some(expanded)
}
/// `:autocmd`
pub fn reovim_autocmd_command(e: &mut ExCommand<'_>) {
    // A copy: expanding and listing below can run code that changes the line.
    let line = e.arg_cstr().to_owned();
    let (text, force) = (line.as_bytes(), e.forceit);
    let mut once = false;
    let mut nested = false;
    let (group, start) = if text.first() == Some(&b'|') {
        e.set_next_in_arg(Some(1));
        (-3, text.len())
    } else {
        groups::parse_argument_group(text)
    };
    let Some(event_end) = groups::skip_event_list(&line.as_c_str()[start..], group != -3) else {
        return;
    };
    let arg = &text[start..];
    let pattern_start = start + event_end + blanks(&arg[event_end..]);
    let mut pattern: Cow<'_, [u8]> = Cow::Borrowed(&[]);
    let mut command = None;
    if text.get(pattern_start) == Some(&b'|') {
        e.set_next_in_arg(Some(pattern_start + 1));
    } else {
        let after_events = &text[pattern_start..];
        let (end, expand) = scan_pattern_token(after_events);
        pattern = Cow::Borrowed(&after_events[..end]);
        if expand && let Some(expanded) = expand_pattern(&pattern) {
            pattern = Cow::Owned(expanded);
        }
        let mut rest = after_events.get(end + 1..).unwrap_or_default();
        rest = &rest[blanks(rest)..];
        let mut invalid = false;
        for _ in 0..2 {
            if rest.is_empty() {
                continue;
            }
            invalid |= consume_flag(&mut once, &mut rest, c"++once");
            invalid |= consume_flag(&mut nested, &mut rest, c"++nested");
            invalid |= consume_flag(&mut nested, &mut rest, c"nested");
        }
        if invalid {
            return;
        }
        if !rest.is_empty() {
            let Some(expanded) =
                super::retired::expand_sfile(&line.as_c_str()[text.len() - rest.len()..])
            else {
                return;
            };
            command = Some(expanded);
        }
    }
    let command = command.as_deref().map_or(&[][..], CStr::to_bytes);
    let all_events = matches!(arg.first(), None | Some(b'*' | b'|'));
    if force == 0 && command.is_empty() {
        super::retired::reovim_autocmd_command_message(1, None, 0);
        super::retired::reovim_autocmd_command_message(9, None, 0);
        if all_events {
            show_all(group, &pattern);
        } else {
            let (event, _) = parse_event(arg);
            debug_assert!(event < super::COUNT);
            show(group, event, &pattern);
        }
    } else if all_events {
        if !command.is_empty() {
            super::retired::reovim_autocmd_command_message(11, None, 0);
        } else {
            super::registration::all_events_bytes(
                &pattern,
                once,
                i32::from(nested),
                command,
                force != 0,
                group,
            );
        }
    } else {
        let mut rest = arg;
        while let Some(&b) = rest.first()
            && b != b'|'
            && !white(b)
        {
            let (event, next) = parse_event(rest);
            rest = &rest[next..];
            debug_assert!(event < super::COUNT);
            if super::registration::event_modify_bytes(
                event,
                &pattern,
                once,
                i32::from(nested),
                command,
                force != 0,
                group,
            ) == 0
            {
                break;
            }
        }
    }
}
/// Sets what the argument of `:autocmd` (or `:doautocmd`) completes to. The result is the offset
/// in `argument` of the command to run on the event, once the cursor is in it.
pub(crate) fn set_context_in_autocmd(
    xp: &Expand,
    argument: &CStr,
    doautocmd: bool,
) -> Option<usize> {
    groups::set_include_groups(false);
    let text = argument.to_bytes();
    let (mut group, mut start) = groups::parse_argument_group(text);
    // A group name that ends at the cursor is what is completed.
    if start == text.len() && group != -3 && text.last().is_some_and(|&byte| !white(byte)) {
        start = 0;
        group = -3;
    }
    match scan_completion_tail(&text[start..], group != -3, doautocmd) {
        CompletionTarget::Events {
            include_groups,
            pattern_offset,
        } => {
            if include_groups {
                groups::set_include_groups(true);
            }
            xp.complete(CONTEXTS[0], argument, start + pattern_offset);
            None
        }
        CompletionTarget::Command { offset } => Some(start + offset),
        CompletionTarget::FilesOrNothing { context } => {
            xp.context.set(context);
            None
        }
    }
}
thread_local! {
    static DEFERRED: Cell<Option<Queue>> = const { Cell::new(None) };
}
/// The child of the main queue for the events of `aucmd_defer`.
pub(crate) fn deferred_events() -> Option<Queue> {
    DEFERRED.get()
}
pub fn reovim_autocmd_queue_init() {
    DEFERRED.set(crate::event::loop_state::main_events().map(Queue::child));
}
pub fn reovim_autocmd_queue_free() {
    if let Some(queue) = DEFERRED.take() {
        queue.free();
    }
}

/// `{HLF_E, HLF_T, HLF_8}`
pub(crate) const HIGHLIGHTS: [i32; 3] = [6, 23, 1];
/// `{EXPAND_EVENTS, EXPAND_FILES, EXPAND_NOTHING}`
pub(crate) const CONTEXTS: [i32; 3] = [10, 2, 0];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_context_in_autocmd_completes_events_or_returns_the_command() {
        let xp = Expand::empty();
        let argument = c"BufNew,BufR";
        assert_eq!(set_context_in_autocmd(&xp, argument, false), None);
        assert_eq!(xp.context.get(), CONTEXTS[0]);
        assert_eq!(xp.pattern().unwrap().to_bytes(), &argument.to_bytes()[7..]);

        assert_eq!(set_context_in_autocmd(&xp, c"BufRead *.c", true), None);
        assert_eq!(xp.context.get(), CONTEXTS[1]);
        assert_eq!(set_context_in_autocmd(&xp, c"BufRead *.c", false), None);
        assert_eq!(xp.context.get(), CONTEXTS[2]);

        let command = set_context_in_autocmd(&xp, c"BufRead *.c echo", false);
        assert_eq!(command, Some(11));
        assert_eq!(xp.context.get(), CONTEXTS[2]);
    }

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
