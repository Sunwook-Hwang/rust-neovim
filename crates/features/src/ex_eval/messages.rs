//! The errors that the running command gave, until they become an exception.
use super::retired::source_place;
use core::{cell::RefCell, ffi::CStr, mem::ManuallyDrop};
use std::ffi::CString;

struct Message {
    text: CString,
    multiline: bool,
    source: Option<CString>,
    source_line: i32,
}

/// Errors in the order they came, and which of them the exception shows.
#[derive(Default)]
pub struct ErrorMessages {
    messages: Vec<Message>,
    /// The message that is thrown, and where its text starts there.
    thrown: (usize, usize),
}

impl ErrorMessages {
    /// Adds `text` to the last message; false when there is none.
    fn extend_last(&mut self, text: &CStr) -> bool {
        let Some(last) = self.messages.last_mut() else {
            return false;
        };
        let mut joined = core::mem::take(&mut last.text).into_bytes();
        joined.extend_from_slice(text.to_bytes());
        // Neither part has a NUL.
        last.text = CString::new(joined).unwrap_or_default();
        if self.messages.len() == 1 {
            self.thrown = (0, 0);
        }
        true
    }

    /// The text that the exception shows; `None` without a message.
    fn thrown_text(&self) -> Option<&[u8]> {
        let (at, start) = self.thrown;
        self.messages.get(at)?.text.to_bytes().get(start..)
    }

    /// The text of the exception that these errors become.
    pub fn exception_text(&self, command: Option<&CStr>) -> CString {
        let shown = self.thrown_text().unwrap_or_default();
        let command = command.map(CStr::to_bytes);
        CString::new(super::lifecycle::format_exception_string_bytes(
            shown, command,
        ))
        .unwrap_or_default()
    }

    /// Where the first error happened, when that has a name. It is given away once.
    pub(super) fn take_source(&mut self) -> Option<(CString, i32)> {
        let first = self.messages.first_mut()?;
        Some((first.source.take()?, first.source_line))
    }

    /// The texts, each with whether it is one of several lines.
    pub fn into_texts(self) -> impl Iterator<Item = (CString, bool)> {
        let texts = self.messages.into_iter();
        texts.map(|message| (message.text, message.multiline))
    }
}

thread_local! {
    /// What the innermost command loop or API call collects; `None` when nothing runs. The end of the
    /// thread drops nothing.
    static COLLECTED: ManuallyDrop<RefCell<Option<ErrorMessages>>> =
        const { ManuallyDrop::new(RefCell::new(None)) };
}

/// The errors from now on are collected apart; the end of this value drops what is left of them and
/// goes on with those from before.
#[must_use]
pub struct Collecting {
    outer: Option<ErrorMessages>,
}

impl Collecting {
    pub fn start() -> Self {
        let outer = COLLECTED.with(|list| list.replace(Some(ErrorMessages::default())));
        Self { outer }
    }
}

impl Drop for Collecting {
    fn drop(&mut self) {
        COLLECTED.with(|list| list.replace(self.outer.take()));
    }
}

/// The errors that were collected, which are no longer; `None` for no error.
pub fn take() -> Option<ErrorMessages> {
    COLLECTED.with(|list| match list.borrow_mut().as_mut() {
        Some(errors) if !errors.messages.is_empty() => Some(core::mem::take(errors)),
        _ => None,
    })
}

/// Collects `text`, or adds it to the last message with `concat`. A `severe` one is thrown instead of
/// the first.
pub(super) fn collect(text: &CStr, multiline: bool, concat: bool, severe: bool) {
    let done = COLLECTED.with(|list| match list.borrow_mut().as_mut() {
        Some(errors) => concat && errors.extend_last(text),
        None => true,
    });
    if done {
        return;
    }
    let (source, source_line) = source_place();
    COLLECTED.with(|list| {
        if let Some(errors) = list.borrow_mut().as_mut() {
            let at = errors.messages.len();
            if at == 0 || severe {
                let start = super::pending::strip_vim_error_prefix_offset(text.to_bytes());
                errors.thrown = (at, start);
            }
            errors.messages.push(Message {
                text: text.to_owned(),
                multiline,
                source,
                source_line,
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{Collecting, collect, take};

    fn thrown() -> Option<Vec<u8>> {
        take().and_then(|errors| errors.thrown_text().map(<[u8]>::to_vec))
    }

    #[test]
    fn nothing_is_collected_outside_of_a_loop() {
        collect(c"E1: lost", false, false, false);
        assert!(take().is_none());
        let outer = Collecting::start();
        collect(c"E2: outer", false, false, false);
        {
            let _inner = Collecting::start();
            assert!(take().is_none());
            collect(c"E3: inner", false, false, false);
        }
        assert_eq!(thrown().as_deref(), Some(&b"E2: outer"[..]));
        assert!(take().is_none());
        drop(outer);
        collect(c"E4: lost", false, false, false);
        assert!(take().is_none());
    }

    #[test]
    fn the_first_or_the_newest_severe_error_is_thrown() {
        let _errors = Collecting::start();
        collect(c"E1: first", false, false, false);
        collect(c"E2: second", false, false, false);
        assert_eq!(thrown().as_deref(), Some(&b"E1: first"[..]));
        collect(c"E1: first", false, false, false);
        collect(c"Vim E123: severe", false, false, true);
        collect(c" and more", false, true, false);
        assert_eq!(thrown().as_deref(), Some(&b"E123: severe and more"[..]));
        collect(c"Vim E123: a", false, false, false);
        collect(c"b", false, true, false);
        assert_eq!(thrown().as_deref(), Some(&b"Vim E123: ab"[..]));
    }
}
