//! A thrown exception and the errors it was made from.
use super::shared::OwnedList;
use core::{cell::Cell, ffi::CStr};
use std::{borrow::Cow, ffi::CString};

/// An error, and where the script was then.
pub struct Message {
    pub text: CString,
    pub multiline: bool,
    pub source: Option<CString>,
    pub source_line: i32,
}

/// Errors in the order they came, and which of them the exception shows.
#[derive(Default)]
pub struct ErrorMessages {
    messages: Vec<Message>,
    /// The message that is thrown, and where its text starts there.
    thrown: (usize, usize),
}

impl ErrorMessages {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    /// Adds `message`. With `thrown_from` it is the one that is thrown, and its text starts there.
    pub fn push(&mut self, message: Message, thrown_from: Option<usize>) {
        if let Some(start) = thrown_from {
            self.thrown = (self.messages.len(), start);
        }
        self.messages.push(message);
    }

    /// Adds `text` to the last message; false when there is none.
    pub fn extend_last(&mut self, text: &CStr) -> bool {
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
    pub fn thrown_text(&self) -> Option<&[u8]> {
        let (at, start) = self.thrown;
        self.messages.get(at)?.text.to_bytes().get(start..)
    }

    /// Where the first error happened, when that has a name. It is given away once.
    pub fn take_source(&mut self) -> Option<(CString, i32)> {
        let first = self.messages.first_mut()?;
        Some((first.source.take()?, first.source_line))
    }

    /// The texts, each with whether it is one of several lines.
    pub fn into_texts(self) -> impl Iterator<Item = (CString, bool)> {
        let texts = self.messages.into_iter();
        texts.map(|message| (message.text, message.multiline))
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
    /// `messages` are the errors it stands for; it was thrown at `place`.
    pub fn new(
        kind: ExceptionKind,
        text: Cow<'static, CStr>,
        messages: ErrorMessages,
        place: (CString, i32),
        stacktrace: OwnedList,
    ) -> Self {
        let (throw_name, throw_line) = place;
        Self {
            kind,
            text,
            messages: Cell::new(messages),
            throw_name,
            throw_line,
            stacktrace,
        }
    }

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

    pub fn stacktrace(&self) -> &OwnedList {
        &self.stacktrace
    }
}
