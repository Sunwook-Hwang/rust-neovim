//! Exception allocation, caught stack and diagnostics on Native-owned storage.
use super::retired::{exc, life};
use super::{
    cleanup::reovim_do_throw,
    conditionals::ConditionalStack,
    current_exception,
    messages::{self, ErrorMessages},
    replace_current_exception, set_current_exception,
};
use crate::value::owned::OwnedList;
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
    mem::ManuallyDrop,
};
use std::{borrow::Cow, ffi::CString, rc::Rc};

const VV_SLOT_EXCEPTION: i32 = 0;
const VV_SLOT_THROWPOINT: i32 = 1;
const TEXT_VIM_PREFIX_ERROR: i32 = 5;
const VERBOSE_REPORT_THRESHOLD: i64 = 13;

/// A thrown exception. Whoever may still end it or go on with it has a share: the state of now, the
/// `:try` it reached, the ones that were caught, and those that set it aside.
pub struct Exception {
    kind: ExceptionKind,
    text: Cow<'static, CStr>,
    /// The errors that became this exception, until they are shown.
    messages: Cell<ErrorMessages>,
    throw_name: CString,
    throw_line: i32,
    stacktrace: OwnedList,
}
impl Exception {
    pub fn kind(&self) -> ExceptionKind {
        self.kind
    }

    /// The text of `v:exception`.
    pub fn text(&self) -> &CStr {
        &self.text
    }

    /// The errors that became this exception. They are given away once.
    pub fn take_messages(&self) -> ErrorMessages {
        self.messages.take()
    }

    /// Where it was thrown: the name, `""` for none, and the line.
    pub fn place(&self) -> (&CStr, i32) {
        (&self.throw_name, self.throw_line)
    }
}

/// What an exception was made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExceptionKind {
    /// `:throw`
    User,
    Error,
    Interrupt,
}

/// Diagnostic message selector passed to `exception_text`.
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

/// Pure Safe Rust formatter for Vim error exceptions (`reovim_get_exception_string`).
/// Formats `"Vim:"` or `"Vim(<cmd>):"` followed by the message, moving a leading
/// `"\"<file>\" E<1..3 digits>:"` filename into the trailing `" (<file>)"` form (capped to
/// 4 bytes matching Native `snprintf(..., 5, " (%s)", ...)`).
pub(crate) fn format_exception_string_bytes(message: &[u8], command: Option<&[u8]>) -> Vec<u8> {
    let cmd = command.filter(|c| !c.is_empty());
    let mut out = Vec::with_capacity(5 + message.len() + cmd.map_or(0, |c| c.len() + 2));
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

fn report(ex: &Exception, kind: ReportKind) {
    if reovim_base::option_values::VERBOSE.get() < VERBOSE_REPORT_THRESHOLD
        && reovim_base::editor_globals::debug_break_level() <= 0
    {
        return;
    }
    let silent = reovim_base::editor_globals::msg_silent();
    if reovim_base::editor_globals::debug_break_level() > 0 {
        reovim_base::editor_globals::set_msg_silent(0);
    } else {
        crate::message::reovim_verbose_enter();
    }
    reovim_base::editor_globals::adjust_no_wait_return(1);
    if reovim_base::editor_globals::debug_break_level() > 0
        || reovim_base::option_values::VERBOSEFILE.first_byte() == 0
    {
        reovim_base::editor_globals::set_msg_scroll(1);
    }
    crate::message::smsg_fmt(
        0,
        super::retired::exception_text(kind as i32),
        &[crate::message::FormatArg::Str(ex.text())],
    );
    crate::message::msg_puts_bytes(b"\n");
    if reovim_base::editor_globals::debug_break_level() > 0
        || reovim_base::option_values::VERBOSEFILE.first_byte() == 0
    {
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
    }
    reovim_base::editor_globals::adjust_no_wait_return(-1);
    if reovim_base::editor_globals::debug_break_level() > 0 {
        reovim_base::editor_globals::set_msg_silent(silent);
    } else {
        crate::message::reovim_verbose_leave();
    }
}
/// Makes the exception that is thrown now. `messages` are the errors it stands for.
fn throw(kind: ExceptionKind, text: Cow<'static, CStr>, mut messages: ErrorMessages) {
    let (throw_name, throw_line) = messages.take_source().unwrap_or_else(|| {
        let (name, line) = super::retired::source_place();
        (name.unwrap_or_default(), line)
    });
    let exception = Rc::new(Exception {
        kind,
        text,
        messages: Cell::new(messages),
        throw_name,
        throw_line,
        stacktrace: crate::runtime::retired::c_stacktrace_create(),
    });
    report(&exception, ReportKind::Thrown);
    set_current_exception(Some(exception));
}
/// Throws `text`, the string of a `:throw`. False when it may not be thrown.
pub(super) fn throw_text(text: CString) -> bool {
    if is_reserved_vim_exception(text.to_bytes()) {
        crate::message::emsg_cstr(super::retired::exception_text(TEXT_VIM_PREFIX_ERROR));
        set_current_exception(None);
        return false;
    }
    throw(ExceptionKind::User, text.into(), ErrorMessages::default());
    true
}
fn is_same(one: Option<&Rc<Exception>>, other: Option<&Rc<Exception>>) -> bool {
    match (one, other) {
        (Some(one), Some(other)) => Rc::ptr_eq(one, other),
        (None, None) => true,
        _ => false,
    }
}
/// Whether `exception`, or none, is the one that is thrown now.
pub(super) fn is_current(exception: Option<&Rc<Exception>>) -> bool {
    is_same(exception, current_exception().as_ref())
}
/// Ends `exception`: it is `finished` after a `:catch`, otherwise it was dropped.
pub fn discard_exception(exception: Option<Rc<Exception>>, finished: bool) {
    if is_current(exception.as_ref()) {
        set_current_exception(None);
    }
    match exception {
        Some(exception) => report(&exception, ReportKind::from_finished(finished)),
        None => crate::message::internal_error(c"discard_exception()"),
    }
}
/// Discards the currently active exception, if any, and clears throw flags.
pub extern "C-unwind" fn reovim_discard_current_exception() {
    if let Some(exception) = replace_current_exception(None) {
        discard_exception(Some(exception), false);
    }
    reovim_base::editor_globals::set_did_throw(false);
    reovim_base::editor_globals::set_need_rethrow(false);
}

thread_local! {
    /// The exceptions whose `:catch` clause runs, the innermost last. The end of the thread drops
    /// nothing.
    static CAUGHT: ManuallyDrop<RefCell<Vec<Rc<Exception>>>> =
        const { ManuallyDrop::new(RefCell::new(Vec::new())) };
}

/// The exceptions that were caught when the debugger started, which are none for its commands.
#[derive(Default)]
pub struct CaughtExceptions(Vec<Rc<Exception>>);

impl CaughtExceptions {
    pub fn set_aside() -> Self {
        Self(CAUGHT.with(|caught| caught.take()))
    }

    pub fn restore(self) {
        drop(CAUGHT.with(|caught| caught.replace(self.0)));
    }
}

/// Sets `v:exception`, `v:throwpoint` and `v:stacktrace` for the `:catch` clause that runs.
fn show_caught(exception: Option<&Exception>) {
    let text = exception.map(|exception| exception.text().to_bytes());
    life::set_text(VV_SLOT_EXCEPTION, text);
    super::retired::set_stacktrace(exception.map(|exception| &exception.stacktrace));
    match exception.map(Exception::place) {
        Some((name, line)) if !name.is_empty() => {
            let mut text = [0u8; super::retired::IOSIZE];
            let n = super::retired::format_throwpoint(&mut text, name, i64::from(line));
            life::set_text(VV_SLOT_THROWPOINT, Some(&text[..n]));
        }
        _ => life::set_text(VV_SLOT_THROWPOINT, None),
    }
}
pub(crate) fn catch_exception(exception: Rc<Exception>) {
    CAUGHT.with(|caught| caught.borrow_mut().push(Rc::clone(&exception)));
    show_caught(Some(&exception));
    report(&exception, ReportKind::Caught);
}
/// The `:catch` clause of `exception` is over; the one around it goes on.
pub(crate) fn finish_exception(exception: Option<Rc<Exception>>) {
    let innermost = CAUGHT.with(|caught| caught.borrow().last().cloned());
    if !is_same(exception.as_ref(), innermost.as_ref()) {
        crate::message::internal_error(c"finish_exception()");
    }
    let around = CAUGHT.with(|caught| {
        let mut caught = caught.borrow_mut();
        // `innermost` keeps it alive here.
        caught.pop();
        caught.last().cloned()
    });
    show_caught(around.as_deref());
    discard_exception(exception, true);
}
/// Turns the errors that were collected into an exception. `command` is the name of the command that
/// gave them.
pub fn reovim_do_errthrow(stack: Option<&mut ConditionalStack>, command: Option<&CStr>) {
    if exc::get_cause_abort() {
        exc::set_cause_abort(false);
        reovim_base::editor_globals::set_force_abort(true);
    }
    let Some(errors) = messages::take() else {
        return;
    };
    let text = errors.exception_text(command);
    throw(ExceptionKind::Error, text.into(), *errors);
    if let Some(stack) = stack {
        reovim_do_throw(stack);
    } else {
        reovim_base::editor_globals::set_need_rethrow(true);
    }
    // An error of the report about the exception is not thrown again.
    drop(messages::take());
}
/// Turns an interrupt inside `:try` into an exception; false when there is nothing to throw.
pub fn reovim_do_intthrow(stack: &mut ConditionalStack) -> bool {
    let thrown = reovim_base::editor_globals::did_throw();
    if !reovim_base::editor_globals::got_int()
        || (reovim_base::editor_globals::trylevel() == 0 && !thrown)
    {
        return false;
    }
    if thrown {
        if current_exception().is_some_and(|thrown| thrown.kind == ExceptionKind::Interrupt) {
            return false;
        }
        reovim_discard_current_exception();
    }
    let text = Cow::Borrowed(c"Vim:Interrupt");
    throw(ExceptionKind::Interrupt, text, ErrorMessages::default());
    reovim_do_throw(stack);
    true
}

#[cfg(test)]
mod exception_safe_tests {
    use super::{
        ReportKind, format_exception_string_bytes, is_reserved_vim_exception,
        starts_with_error_code,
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
    fn report_kind_follows_how_an_exception_ended() {
        assert_eq!(ReportKind::from_finished(true), ReportKind::Finished);
        assert_eq!(ReportKind::from_finished(false), ReportKind::Discarded);
    }
}
