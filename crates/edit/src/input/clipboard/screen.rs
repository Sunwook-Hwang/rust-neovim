//! The clipboard of the screen where a key was pressed last.
//!
//! What is copied waits until the editor waits for the next key. Many yanks in a row are then sent once, and a
//! `TextYankPost` autocommand that writes to the clipboard of the terminal by itself, also from `vim.schedule()`,
//! was there first: its text goes, and the one here does not.
#![forbid(unsafe_code)]

use super::super::{buffer, register};
use crate::message::give_warning_cstr;
use core::cell::{Cell, RefCell};
use reovim_base::{
    clipboard_screens::{self, Answer, Event, Selection},
    editor_globals,
    yank_register::{RegisterLine, YankRegister},
};
use std::{
    borrow::Cow,
    ffi::{CStr, CString},
    rc::Rc,
    time::{Duration, Instant},
};

/// A register on its way to a screen.
struct Copied {
    channel: u64,
    register: Rc<YankRegister>,
    /// [`clipboard_screens::written_by_scripts`] when it was copied.
    by_scripts: u32,
}

/// What was sent last. A clipboard has only text: when it still has this one, the type is known too.
struct Sent {
    text: Rc<[u8]>,
    register: Rc<YankRegister>,
}

thread_local! {
    static ANY_COPIED: Cell<bool> = const { Cell::new(false) };
    static COPIED: RefCell<[Option<Copied>; 2]> = const { RefCell::new([None, None]) };
    static SENT: RefCell<[Option<Sent>; 2]> = const { RefCell::new([None, None]) };
    static REQUEST: Cell<i64> = const { Cell::new(0) };
    /// A screen that did not answer. It is not asked again until it does answer.
    static SILENT: Cell<Option<u64>> = const { Cell::new(None) };
}

/// Gives `register` to the clipboard of the current screen.
pub(crate) fn copy(selection: Selection, register: Rc<YankRegister>) {
    let Some(channel) = clipboard_screens::current() else {
        return;
    };
    let copied = Copied {
        channel,
        register,
        by_scripts: clipboard_screens::written_by_scripts(selection),
    };
    COPIED.with_borrow_mut(|all| all[selection.index()] = Some(copied));
    ANY_COPIED.set(true);
}

/// As [`copy`], for `text` that a program in a `:terminal` copied.
pub fn copy_text(selection: Selection, text: &[u8]) {
    copy(selection, Rc::new(register_of(selection, text)));
}

/// Whether [`send_copied`] has something to do.
#[inline]
pub(crate) fn any_copied() -> bool {
    ANY_COPIED.get()
}

/// Sends what [`copy`] was given last for each selection.
pub fn send_copied() {
    if !ANY_COPIED.replace(false) {
        return;
    }
    for selection in [Selection::Clipboard, Selection::Primary] {
        let copied = COPIED.with_borrow_mut(|all| all[selection.index()].take());
        let Some(copied) = copied else {
            continue;
        };
        if copied.by_scripts != clipboard_screens::written_by_scripts(selection) {
            continue;
        }
        let register = copied.register;
        let text: Rc<[u8]> = text_of(&register).into();
        let event = Event::Set {
            selection,
            text: &text,
            regtype: &type_name(&register),
        };
        if clipboard_screens::tell(copied.channel, &event) {
            SENT.with_borrow_mut(|all| all[selection.index()] = Some(Sent { text, register }));
        }
    }
}

/// The text of `register` for other programs: valid UTF-8, with a line end behind the last line unless only
/// characters were copied.
fn text_of(register: &YankRegister) -> Vec<u8> {
    let lines = register.lines();
    let size = lines.iter().map(|line| line.as_bytes().len() + 1).sum();
    let mut text = Vec::with_capacity(size);
    for line in lines {
        let start = text.len();
        text.extend_from_slice(line.as_bytes());
        // A NUL of the buffer is a line break in memory.
        text[start..]
            .iter_mut()
            .filter(|byte| **byte == b'\n')
            .for_each(|byte| *byte = 0);
        text.push(b'\n');
    }
    if register.motion == super::MOTION_CHAR {
        text.pop();
    }
    match String::from_utf8_lossy(&text) {
        Cow::Borrowed(_) => text,
        Cow::Owned(valid) => valid.into_bytes(),
    }
}

/// What `getregtype()` calls the type of `register`.
fn type_name(register: &YankRegister) -> Vec<u8> {
    match register.motion {
        super::MOTION_LINE => b"V".to_vec(),
        super::MOTION_BLOCK => format!("\x16{}", register.width + 1).into_bytes(),
        _ => b"v".to_vec(),
    }
}

/// A register with `text`, which other programs may have copied.
fn register_of(selection: Selection, text: &[u8]) -> YankRegister {
    let own = SENT.with_borrow(|all| {
        let sent = all[selection.index()].as_ref()?;
        (*sent.text == *text).then(|| Rc::clone(&sent.register))
    });
    if let Some(own) = own {
        let lines = own.lines().iter().cloned();
        return YankRegister::new(own.motion, own.width, 0, lines);
    }
    let line = |line: &[u8]| {
        let mut line = Cow::Borrowed(line);
        if memchr::memchr(0, &line).is_some() {
            line.to_mut()
                .iter_mut()
                .filter(|byte| **byte == 0)
                .for_each(|byte| *byte = b'\n');
        }
        RegisterLine::new(&line)
    };
    let lines = (!text.is_empty()).then(|| text.split(|&byte| byte == b'\n').map(line));
    let mut register = YankRegister::new(super::MOTION_UNKNOWN, 0, 0, lines.into_iter().flatten());
    register::finish_register(&mut register, true);
    register
}

const NO_ANSWER: &[u8] = b"clipboard: the terminal does not answer";
const PLAIN_PUT_WAIT: Duration = Duration::from_millis(200);

/// Says why the clipboard is not known. Its register is then the last yank, as for a provider that fails.
fn warn(why: &[u8]) {
    let text = [why, b": the last yank is used"].concat();
    give_warning_cstr(&CString::new(text).unwrap_or_default(), true, true);
}

/// Asks the current screen for its clipboard for a plain `p` when outside is newer.
/// Waits at most 200 ms silently; returns `None` on timeout, error, or empty clipboard so the caller
/// puts the editor's own register.
pub(crate) fn paste_outside() -> Option<YankRegister> {
    let channel = clipboard_screens::current()?;
    send_copied();
    let late = clipboard_screens::take_answer().is_some_and(|answer| answer.text.is_some());
    if late {
        SILENT.set(None);
    }
    if SILENT.get() == Some(channel) {
        return None;
    }
    let request = REQUEST.get() + 1;
    REQUEST.set(request);
    if !clipboard_screens::tell(
        channel,
        &Event::Get {
            selection: Selection::Clipboard,
            request,
            named: false,
        },
    ) {
        return None;
    }
    match wait_until(PLAIN_PUT_WAIT, request, channel) {
        Waited::Answer(Answer {
            text: Some(text), ..
        }) if !text.is_empty() => Some(register_of(Selection::Clipboard, &text)),
        _ => {
            clipboard_screens::clear_outside_changed(channel);
            None
        }
    }
}

/// Asks the current screen for its clipboard. `None` when it does not tell; a message says so unless `quiet`.
/// When the register was not `named`, 'clipboard' made it this one: the own text is as good, without a word.
pub(super) fn paste(selection: Selection, named: bool, quiet: bool) -> Option<YankRegister> {
    let quiet = quiet || !named;
    let channel = clipboard_screens::current()?;
    send_copied();
    let late = clipboard_screens::take_answer().is_some_and(|answer| answer.text.is_some());
    if late {
        SILENT.set(None);
    }
    if SILENT.get() == Some(channel) {
        if !quiet {
            warn(NO_ANSWER);
        }
        return None;
    }
    let request = REQUEST.get() + 1;
    REQUEST.set(request);
    let question = Event::Get {
        selection,
        request,
        named,
    };
    if !clipboard_screens::tell(channel, &question) {
        return None;
    }
    match wait_for(request, channel, quiet) {
        Waited::Answer(Answer {
            text: Some(text), ..
        }) => Some(register_of(selection, &text)),
        Waited::Answer(Answer { reason, .. }) => {
            if let Some(reason) = reason.filter(|_| !quiet) {
                warn(&reason);
            }
            None
        }
        Waited::TooLong => {
            SILENT.set(Some(channel));
            if !quiet {
                warn(NO_ANSWER);
            }
            None
        }
        Waited::Stopped => None,
    }
}

enum Waited {
    Answer(Answer),
    /// CTRL-C, or the screen went away.
    Stopped,
    TooLong,
}

/// Shows `text` where the next message goes, which then does not need a line of its own.
fn tell(text: &CStr) {
    crate::message::msg_cstr(text, 0);
    editor_globals::set_msg_didout(false);
    editor_globals::set_msg_col(0);
}

/// Waits for the answer to `request`: one second, and when not `quiet` more, with a message.
fn wait_for(request: i64, channel: u64, quiet: bool) -> Waited {
    let waited = wait_until(Duration::from_secs(1), request, channel);
    if quiet || !matches!(waited, Waited::TooLong) {
        return waited;
    }
    // The terminal may ask its user first.
    tell(c"Waiting for the clipboard of the terminal. Press Ctrl-C to interrupt...");
    crate::upcalls_l6_ui::reovim_upcall_l6u_flush();
    let waited = wait_until(Duration::from_secs(9), request, channel);
    tell(c"");
    waited
}

/// Nothing runs meanwhile but what may run while the editor is busy.
fn wait_until(limit: Duration, request: i64, channel: u64) -> Waited {
    let start = Instant::now();
    loop {
        if let Some(answer) = clipboard_screens::take_answer()
            && answer.request == request
        {
            return Waited::Answer(answer);
        }
        if editor_globals::got_int() {
            // As `vim.wait()`: the key is used up.
            editor_globals::set_got_int(false);
            buffer::reovim_vgetc();
            return Waited::Stopped;
        }
        if !clipboard_screens::is_attached(channel) {
            return Waited::Stopped;
        }
        let left = limit.saturating_sub(start.elapsed());
        if left.is_zero() {
            return Waited::TooLong;
        }
        crate::event::loop_state::run_fast_or_poll(left.as_millis().max(1) as i64);
    }
}
