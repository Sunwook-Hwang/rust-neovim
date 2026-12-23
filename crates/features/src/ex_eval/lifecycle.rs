//! Exception allocation, caught stack and diagnostics on Native-owned storage.
use super::retired::{exc, life};
use super::{Message, reovim_free_msglist};
use crate::allocation::{reovim_xmalloc, reovim_xmemdupz, reovim_xstrdup};
use core::{
    ffi::{CStr, c_void},
    ptr,
};

const VV_SLOT_EXCEPTION: i32 = 0;
const VV_SLOT_THROWPOINT: i32 = 1;
const TEXT_LINE_FORMAT: i32 = 3;
const TEXT_PLAIN_FORMAT: i32 = 4;
const TEXT_VIM_PREFIX_ERROR: i32 = 5;
const TEXT_OUT_OF_MEMORY: i32 = 6;
const VERBOSE_REPORT_THRESHOLD: i64 = 13;

#[repr(C)]
pub struct Exception {
    pub kind: i32,
    pub value: *mut u8,
    pub messages: *mut Message,
    pub throw_name: *mut u8,
    pub throw_line: i32,
    pub stacktrace: *mut c_void,
    pub caught: *mut Exception,
}

/// Discriminant values stored in `Exception::kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub(crate) enum ExceptionKind {
    User = 0,
    Error = 1,
    Interrupt = 2,
}

impl ExceptionKind {
    #[inline]
    pub(crate) const fn should_free_value(raw_kind: i32) -> bool {
        raw_kind != Self::Interrupt as i32
    }

    #[inline]
    pub(crate) const fn has_message_list(raw_kind: i32) -> bool {
        raw_kind == Self::Error as i32
    }
}

/// Diagnostic message selector passed to `life::text()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
enum ReportKind {
    Thrown = 0,
    Finished = 1,
    Discarded = 2,
    Caught = 7,
}

impl ReportKind {
    #[inline]
    const fn from_finished(finished: bool) -> Self {
        if finished {
            Self::Finished
        } else {
            Self::Discarded
        }
    }
}

/// Pure Safe Rust check for Vim's reserved `"Vim"`, `"Vim:..."`, `"Vim(...)"` exception prefixes.
#[inline]
pub(crate) fn is_reserved_vim_exception(bytes: &[u8]) -> bool {
    bytes.starts_with(b"Vim") && matches!(bytes.get(3), None | Some(b':' | b'('))
}

/// Pure Safe Rust check for a leading `"E<1..3 digits>:"` Vim error code prefix.
#[inline]
pub(crate) fn starts_with_error_code(bytes: &[u8]) -> bool {
    let Some(after_e) = bytes.strip_prefix(b"E") else {
        return false;
    };
    let digits = after_e
        .iter()
        .take(3)
        .take_while(|b| b.is_ascii_digit())
        .count();
    (1..=3).contains(&digits) && after_e.get(digits) == Some(&b':')
}

/// Copies as much of `src` as fits into `dst` while reserving a trailing NUL byte.
pub(crate) fn write_cstr_truncated(dst: &mut [u8], src: &[u8]) {
    if dst.is_empty() {
        return;
    }
    let copied = src.len().min(dst.len() - 1);
    dst[..copied].copy_from_slice(&src[..copied]);
    dst[copied] = 0;
}

/// Pure Safe Rust formatter for Vim error exceptions (`reovim_get_exception_string`).
/// Formats `"Vim:"` or `"Vim(<cmd>):"` followed by the message, moving a leading
/// `"\"<file>\" E<1..3 digits>:"` filename into the trailing `" (<file>)"` form (capped to
/// 4 bytes matching Native `snprintf(..., 5, " (%s)", ...)`).
pub(crate) fn format_exception_string_bytes(message: &[u8], command: Option<&[u8]>) -> Vec<u8> {
    let cmd = command.filter(|c| !c.is_empty());
    let mut out = Vec::with_capacity(4 + message.len() + cmd.map_or(0, |c| c.len() + 2));
    if let Some(c) = cmd {
        out.extend_from_slice(b"Vim(");
        out.extend_from_slice(c);
        out.extend_from_slice(b"):");
    } else {
        out.extend_from_slice(b"Vim:");
    }
    if message.starts_with(b"\"")
        && let Some(i) = (3..message.len())
            .find(|&i| message[i - 2..i] == *b"\" " && starts_with_error_code(&message[i..]))
    {
        out.extend_from_slice(&message[i..]);
        // Native snprintf uses size 5, intentionally retaining at most
        // four output bytes even for a multibyte filename.
        out.extend_from_slice(b" (");
        let file = &message[1..i - 2];
        let copied = file.len().min(2);
        out.extend_from_slice(&file[..copied]);
        if 2 + copied < 4 {
            out.push(b')');
        }
        return out;
    }
    out.extend_from_slice(message);
    out
}

fn report(ex: &Exception, kind: ReportKind, preserve_io: bool) {
    // SAFETY: `ex.value` is a live NUL-terminated string and main-thread verbose/IO globals are valid.
    unsafe {
        if reovim_base::option_values::VERBOSE.get() < VERBOSE_REPORT_THRESHOLD
            && reovim_base::editor_globals::debug_break_level() <= 0
        {
            return;
        }
        let silent = reovim_base::editor_globals::msg_silent();
        let saved_io = preserve_io.then(|| CStr::from_ptr(life::io().cast()).to_bytes().to_vec());
        if reovim_base::editor_globals::debug_break_level() > 0 {
            reovim_base::editor_globals::set_msg_silent(0);
        } else {
            (life::verbose_enter())();
        }
        reovim_base::editor_globals::adjust_no_wait_return(1);
        if reovim_base::editor_globals::debug_break_level() > 0
            || reovim_base::option_values::VERBOSEFILE.first_byte() == 0
        {
            reovim_base::editor_globals::set_msg_scroll(1);
        }
        (life::emit())((life::text())(kind as i32), ex.value);
        (life::puts())(c"\n".as_ptr().cast());
        if reovim_base::editor_globals::debug_break_level() > 0
            || reovim_base::option_values::VERBOSEFILE.first_byte() == 0
        {
            reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
        }
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        if reovim_base::editor_globals::debug_break_level() > 0 {
            reovim_base::editor_globals::set_msg_silent(silent);
        } else {
            (life::verbose_leave())();
        }
        if let Some(saved) = saved_io {
            let io_buf = core::slice::from_raw_parts_mut(life::io(), life::io_size());
            write_cstr_truncated(io_buf, &saved);
        }
    }
}
/// # Safety
/// Inputs and message mutation permissions follow get_exception_string's Native contract.
pub unsafe extern "C-unwind" fn reovim_get_exception_string(
    value: *mut c_void,
    kind: i32,
    command: *const u8,
    should_free: *mut bool,
) -> *mut u8 {
    // SAFETY: `value` is a live `Message*` when `kind == 1`, `command` is NULL or NUL-terminated,
    // and `should_free` is writable.
    unsafe {
        if kind != ExceptionKind::Error as i32 {
            *should_free = false;
            return value.cast();
        }
        *should_free = true;
        let message = (*value.cast::<Message>()).throw_message;
        let msg_bytes = CStr::from_ptr(message.cast()).to_bytes();
        let cmd_bytes = (!command.is_null()).then(|| CStr::from_ptr(command.cast()).to_bytes());
        let formatted = format_exception_string_bytes(msg_bytes, cmd_bytes);
        reovim_xmemdupz(formatted.as_ptr().cast(), formatted.len()).cast()
    }
}
pub(crate) fn reovim_throw_exception(value: *mut c_void, kind: i32, command: *const u8) -> i32 {
    // SAFETY: `value` is a valid NUL-terminated string when `kind == 0`, or a `Message*` when `kind == 1`.
    unsafe {
        if kind == ExceptionKind::User as i32
            && is_reserved_vim_exception(CStr::from_ptr(value.cast()).to_bytes())
        {
            (life::error())((life::text())(TEXT_VIM_PREFIX_ERROR));
            *exc::current() = ptr::null_mut();
            return 0;
        }
        let mut owned = false;
        let exc_value = reovim_get_exception_string(value, kind, command, &mut owned);
        if exc_value.is_null() && owned {
            reovim_base::editor_globals::set_suppress_errthrow(true);
            (life::error())((life::text())(TEXT_OUT_OF_MEMORY));
            *exc::current() = ptr::null_mut();
            return 0;
        }
        let is_error = ExceptionKind::has_message_list(kind);
        let (throw_name, throw_line) = if is_error && !(*value.cast::<Message>()).source.is_null() {
            let entry = &mut *value.cast::<Message>();
            let name = entry.source;
            entry.source = ptr::null_mut();
            (name, entry.source_line)
        } else {
            let mut name = (life::source_name())();
            if name.is_null() {
                name = reovim_xstrdup(c"".as_ptr().cast());
            }
            (name, (life::source_line())())
        };
        let stacktrace = (life::stacktrace())();
        (life::list_ref())(stacktrace);
        let ex = reovim_xmalloc(size_of::<Exception>()).cast::<Exception>();
        ex.write(Exception {
            kind,
            value: exc_value,
            messages: if is_error {
                value.cast()
            } else {
                ptr::null_mut()
            },
            throw_name,
            throw_line,
            stacktrace,
            caught: ptr::null_mut(),
        });
        report(&*ex, ReportKind::Thrown, false);
        *exc::current() = ex.cast();
        1
    }
}
/// # Safety
/// `ex` is a live `except_T*` (or null) whose owned fields are valid to free on the editor main thread.
pub unsafe extern "C-unwind" fn reovim_discard_exception(ex: *mut Exception, finished: bool) {
    // SAFETY: Caller upholds the enclosing `unsafe fn` contract for `ex`.
    unsafe {
        if *exc::current() == ex.cast() {
            *exc::current() = ptr::null_mut();
        }
        if ex.is_null() {
            (life::internal_error())(c"discard_exception()".as_ptr().cast());
            return;
        }
        let ex_ref = &*ex;
        report(ex_ref, ReportKind::from_finished(finished), true);
        if ExceptionKind::should_free_value(ex_ref.kind) {
            reovim_base::allocation::ops::free(ex_ref.value.cast());
        }
        if ExceptionKind::has_message_list(ex_ref.kind) {
            reovim_free_msglist(ex_ref.messages);
        }
        reovim_base::allocation::ops::free(ex_ref.throw_name.cast());
        (life::list_unref())(ex_ref.stacktrace);
        reovim_base::allocation::ops::free(ex.cast());
    }
}
/// Discards the currently active exception, if any, and clears throw flags.
pub extern "C-unwind" fn reovim_discard_current_exception() {
    // SAFETY: Editor-thread exception globals are valid for the lifetime of the editor.
    unsafe {
        let current = *exc::current();
        if !current.is_null() {
            reovim_discard_exception(current.cast(), false);
        }
        reovim_base::editor_globals::set_did_throw(false);
        reovim_base::editor_globals::set_need_rethrow(false);
    }
}
fn throwpoint(throw_name: Option<&CStr>, throw_line: i32) {
    match throw_name.filter(|name| !name.to_bytes().is_empty()) {
        Some(name) => {
            let format_kind = if throw_line != 0 {
                TEXT_LINE_FORMAT
            } else {
                TEXT_PLAIN_FORMAT
            };
            let n = (life::format_point())(
                life::io(),
                life::io_size(),
                (life::text())(format_kind),
                name.as_ptr().cast(),
                i64::from(throw_line),
            );
            (life::set_string())(VV_SLOT_THROWPOINT, life::io(), n as isize);
        }
        None => {
            (life::set_string())(VV_SLOT_THROWPOINT, ptr::null(), -1);
        }
    }
}
pub(crate) fn reovim_catch_exception(ex: &mut Exception) {
    // SAFETY: `ex` is a live `except_T` and caught-stack globals are valid on the editor main thread.
    let throw_name = unsafe {
        ex.caught = *life::caught();
        *life::caught() = ex;
        (life::set_string())(VV_SLOT_EXCEPTION, ex.value, -1);
        (life::set_list())(ex.stacktrace);
        (!ex.throw_name.is_null()).then(|| CStr::from_ptr(ex.throw_name.cast()))
    };
    throwpoint(throw_name, ex.throw_line);
    report(ex, ReportKind::Caught, false);
}
pub(crate) fn reovim_finish_exception(ex: *mut Exception) {
    // SAFETY: `ex` matches the top of the caught stack on the editor main thread.
    unsafe {
        if ex != *life::caught() {
            (life::internal_error())(c"finish_exception()".as_ptr().cast());
        }
        *life::caught() = (**life::caught()).caught;
        let head = *life::caught();
        if !head.is_null() {
            let head_ref = &*head;
            (life::set_string())(VV_SLOT_EXCEPTION, head_ref.value, -1);
            (life::set_list())(head_ref.stacktrace);
            let throw_name = (!head_ref.throw_name.is_null())
                .then(|| CStr::from_ptr(head_ref.throw_name.cast()));
            throwpoint(throw_name, head_ref.throw_line);
        } else {
            (life::set_string())(VV_SLOT_EXCEPTION, ptr::null(), -1);
            (life::set_string())(VV_SLOT_THROWPOINT, ptr::null(), -1);
            (life::set_list())(ptr::null_mut());
        }
        reovim_discard_exception(ex, true);
    }
}
pub extern "C-unwind" fn reovim_do_errthrow(stack: *mut c_void, command: *const u8) {
    // SAFETY: `stack` is a valid `cstack_T*` (or null) and `command` is null or NUL-terminated.
    unsafe {
        if exc::get_cause_abort() {
            exc::set_cause_abort(false);
            reovim_base::editor_globals::set_force_abort(true);
        }
        let messages_slot = *exc::messages();
        if messages_slot.is_null() || (*messages_slot).is_null() {
            return;
        }
        if reovim_throw_exception(
            (*messages_slot).cast(),
            ExceptionKind::Error as i32,
            command,
        ) == 0
        {
            reovim_free_msglist(*messages_slot);
        } else if !stack.is_null() {
            (life::do_throw())(stack);
        } else {
            reovim_base::editor_globals::set_need_rethrow(true);
        }
        *messages_slot = ptr::null_mut();
    }
}
pub extern "C-unwind" fn reovim_do_intthrow(stack: *mut c_void) -> bool {
    // SAFETY: `stack` is a valid `cstack_T*` on the editor main thread.
    unsafe {
        if !reovim_base::editor_globals::got_int()
            || (reovim_base::editor_globals::trylevel() == 0
                && !reovim_base::editor_globals::did_throw())
        {
            return false;
        }
        if !(life::interrupt_throws())() {
            if reovim_base::editor_globals::did_throw() {
                reovim_discard_current_exception();
            }
            return true;
        }
        if reovim_base::editor_globals::did_throw() {
            let current = (*exc::current()).cast::<Exception>();
            if (*current).kind == ExceptionKind::Interrupt as i32 {
                return false;
            }
            reovim_discard_current_exception();
        }
        if reovim_throw_exception(
            c"Vim:Interrupt".as_ptr().cast_mut().cast(),
            ExceptionKind::Interrupt as i32,
            ptr::null(),
        ) != 0
        {
            (life::do_throw())(stack);
        }
        true
    }
}

#[cfg(test)]
mod exception_safe_tests {
    use super::{
        ExceptionKind, ReportKind, format_exception_string_bytes, is_reserved_vim_exception,
        starts_with_error_code, write_cstr_truncated,
    };

    #[test]
    fn reserved_vim_exception_matches_exact_prefixes() {
        assert!(is_reserved_vim_exception(b"Vim"));
        assert!(is_reserved_vim_exception(b"Vim:E123"));
        assert!(is_reserved_vim_exception(b"Vim(edit):E1"));
        assert!(!is_reserved_vim_exception(b"Vimmer"));
        assert!(!is_reserved_vim_exception(b"Vi"));
    }

    #[test]
    fn error_code_prefix_accepts_one_to_three_digits() {
        assert!(starts_with_error_code(b"E1: msg"));
        assert!(starts_with_error_code(b"E12: msg"));
        assert!(starts_with_error_code(b"E492: msg"));
        assert!(!starts_with_error_code(b"E: msg"));
        assert!(!starts_with_error_code(b"E1234: msg"));
        assert!(!starts_with_error_code(b"E12x: msg"));
        assert!(!starts_with_error_code(b"X12: msg"));
    }

    #[test]
    fn format_exception_string_handles_plain_command_and_quoted_file() {
        assert_eq!(
            format_exception_string_bytes(b"E492: Not an editor command", None),
            b"Vim:E492: Not an editor command"
        );
        assert_eq!(
            format_exception_string_bytes(b"E484: Can't open file", Some(b"source")),
            b"Vim(source):E484: Can't open file"
        );
        assert_eq!(
            format_exception_string_bytes(b"\"a\" E12: bad", Some(b"edit")),
            b"Vim(edit):E12: bad (a)"
        );
        assert_eq!(
            format_exception_string_bytes(b"\"foo.txt\" E123: bad", None),
            b"Vim:E123: bad (fo"
        );
        assert_eq!(
            format_exception_string_bytes(b"\"\" E12: empty", None),
            b"Vim:E12: empty ()"
        );
        assert_eq!(
            format_exception_string_bytes(b"\"foo\" bar \"baz\" E12: multi", None),
            b"Vim:E12: multi (fo"
        );
    }

    #[test]
    fn write_cstr_truncated_preserves_nul_terminator_and_bounds() {
        let mut empty = [];
        write_cstr_truncated(&mut empty, b"abc");

        let mut exact = [0xff; 4];
        write_cstr_truncated(&mut exact, b"abc");
        assert_eq!(&exact, b"abc\0");

        let mut truncated = [0xff; 4];
        write_cstr_truncated(&mut truncated, b"abcdef");
        assert_eq!(&truncated, b"abc\0");

        let mut shorter = [0xff; 6];
        write_cstr_truncated(&mut shorter, b"hi");
        assert_eq!(&shorter[..3], b"hi\0");
    }

    #[test]
    fn exception_and_report_kind_predicates_match_contract() {
        assert!(ExceptionKind::should_free_value(ExceptionKind::User as i32));
        assert!(ExceptionKind::should_free_value(
            ExceptionKind::Error as i32
        ));
        assert!(!ExceptionKind::should_free_value(
            ExceptionKind::Interrupt as i32
        ));
        assert!(!ExceptionKind::has_message_list(ExceptionKind::User as i32));
        assert!(ExceptionKind::has_message_list(ExceptionKind::Error as i32));
        assert!(!ExceptionKind::has_message_list(
            ExceptionKind::Interrupt as i32
        ));
        assert_eq!(ReportKind::from_finished(true), ReportKind::Finished);
        assert_eq!(ReportKind::from_finished(false), ReportKind::Discarded);
    }
}
