//! The errors that the running command gave, until they become an exception.
pub use crate::value::exception::ErrorMessages;
use crate::value::exception::{Exception, Message};
use core::{cell::Cell, ffi::CStr, mem::ManuallyDrop};
use std::{ffi::CString, rc::Rc};

/// What the innermost command loop or API call collects. It is one of these for each call from Lua,
/// so the errors are on the heap: there are none in most.
#[derive(Default)]
enum Collected {
    /// Nothing runs that would take an error.
    #[default]
    Off,
    Nothing,
    /// One error or more.
    Errors(Box<ErrorMessages>),
}

/// What went wrong and is on its way to whoever takes it.
struct InFlight {
    /// The exception that is thrown now.
    exception: Cell<Option<Rc<Exception>>>,
    errors: Cell<Collected>,
}

thread_local! {
    /// The end of the thread drops nothing.
    static IN_FLIGHT: ManuallyDrop<InFlight> = const {
        ManuallyDrop::new(InFlight {
            exception: Cell::new(None),
            errors: Cell::new(Collected::Off),
        })
    };
}

/// The exception that is thrown now.
pub fn current_exception() -> Option<Rc<Exception>> {
    IN_FLIGHT.with(|now| {
        let exception = now.exception.take();
        now.exception.set(exception.clone());
        exception
    })
}

/// Makes `exception` the one that is thrown now and gives the one from before.
#[inline]
pub fn replace_current_exception(exception: Option<Rc<Exception>>) -> Option<Rc<Exception>> {
    IN_FLIGHT.with(|now| now.exception.replace(exception))
}

/// An API call starts with nothing in flight. What was is back at the end of this value.
#[must_use]
pub struct SetAside {
    /// `None` once it is back.
    before: Option<Before>,
}

struct Before {
    exception: Option<Rc<Exception>>,
    errors: Collected,
}

impl Before {
    #[inline]
    fn put_back(self, now: &InFlight) {
        now.errors.set(self.errors);
        now.exception.set(self.exception);
    }
}

impl SetAside {
    #[inline]
    pub fn start() -> Self {
        let before = IN_FLIGHT.with(|now| Before {
            exception: now.exception.take(),
            errors: now.errors.replace(Collected::Nothing),
        });
        Self {
            before: Some(before),
        }
    }

    /// Ends this unless an error was collected; whether it did.
    #[inline]
    pub fn end_without_error(&mut self) -> bool {
        IN_FLIGHT.with(|now| {
            let errors = now.errors.take();
            if matches!(errors, Collected::Errors(_)) {
                now.errors.set(errors);
                return false;
            }
            if let Some(before) = self.before.take() {
                before.put_back(now);
            }
            true
        })
    }
}

impl Drop for SetAside {
    #[inline]
    fn drop(&mut self) {
        if let Some(before) = self.before.take() {
            IN_FLIGHT.with(|now| before.put_back(now));
        }
    }
}

/// The errors from now on are collected apart; the end of this value drops what is left of them and
/// goes on with those from before.
#[must_use]
pub struct Collecting {
    outer: Collected,
}

impl Collecting {
    #[inline]
    pub fn start() -> Self {
        Self {
            outer: IN_FLIGHT.with(|now| now.errors.replace(Collected::Nothing)),
        }
    }
}

impl Drop for Collecting {
    #[inline]
    fn drop(&mut self) {
        IN_FLIGHT.with(|now| now.errors.set(core::mem::take(&mut self.outer)));
    }
}

/// Whether an error was collected.
#[inline]
pub(super) fn are_collected() -> bool {
    IN_FLIGHT.with(|now| {
        let errors = now.errors.take();
        let any = matches!(errors, Collected::Errors(_));
        now.errors.set(errors);
        any
    })
}

/// The errors that were collected, which are no longer; `None` for no error.
#[inline]
pub fn take() -> Option<Box<ErrorMessages>> {
    IN_FLIGHT.with(|now| match now.errors.replace(Collected::Nothing) {
        Collected::Errors(errors) => Some(errors),
        none => {
            now.errors.set(none);
            None
        }
    })
}

/// Collects `text`, or adds it to the last message with `concat`. A `severe` one is thrown instead of
/// the first. `place` gives where the script is, for an error that is not added to another.
pub(super) fn collect(
    text: &CStr,
    multiline: bool,
    concat: bool,
    severe: bool,
    place: impl FnOnce() -> (Option<CString>, i32),
) {
    IN_FLIGHT.with(|now| {
        let mut errors = match now.errors.take() {
            Collected::Off => return,
            Collected::Nothing => Box::default(),
            Collected::Errors(errors) => errors,
        };
        if !(concat && errors.extend_last(text)) {
            let (source, source_line) = place();
            let thrown_from = (errors.is_empty() || severe)
                .then(|| super::pending::strip_vim_error_prefix_offset(text.to_bytes()));
            let message = Message {
                text: text.to_owned(),
                multiline,
                source,
                source_line,
            };
            errors.push(message, thrown_from);
        }
        now.errors.set(Collected::Errors(errors));
    });
}

#[cfg(test)]
mod tests {
    use super::{Collecting, take};
    use core::ffi::CStr;

    fn collect(text: &CStr, multiline: bool, concat: bool, severe: bool) {
        super::collect(text, multiline, concat, severe, || (None, 0));
    }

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
    fn an_api_call_gives_back_what_it_set_aside() {
        let _errors = Collecting::start();
        collect(c"E1: before", false, false, false);
        let mut call = super::SetAside::start();
        assert!(take().is_none());
        collect(c"E2: in the call", false, false, false);
        assert!(!call.end_without_error());
        assert_eq!(thrown().as_deref(), Some(&b"E2: in the call"[..]));
        drop(call);
        assert_eq!(thrown().as_deref(), Some(&b"E1: before"[..]));
        collect(c"E3: before", false, false, false);
        let mut call = super::SetAside::start();
        assert!(call.end_without_error());
        drop(call);
        assert_eq!(thrown().as_deref(), Some(&b"E3: before"[..]));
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
