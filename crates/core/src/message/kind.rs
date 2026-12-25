//! The kind and the id of the next message.
use super::retired::K_OBJECT_TYPE_STRING;
use crate::script::api_object::{ApiData, ApiObject, ApiString};
use core::cell::Cell;
use core::ffi::CStr;
use core::sync::atomic::{AtomicU8, Ordering};
use reovim_base::message_kind::MessageKind;
use std::rc::Rc;
use std::thread::LocalKey;

/// The kind of a message, or the name of its trigger: one of the editor, or the text a caller of
/// `nvim_echo()` gave, which the pending message and the history share.
#[derive(Debug, Clone)]
pub enum PendingKind {
    Editor(MessageKind),
    Caller(Rc<CStr>),
}
thread_local! {
    static LAST_CALLER: Cell<Option<Rc<CStr>>> = const { Cell::new(None) };
}
impl PendingKind {
    /// The kind `text` of a caller. A plugin sends the same kind again and again: an equal text
    /// is shared with the last call, not copied.
    pub fn caller(text: &CStr) -> Self {
        LAST_CALLER.with(|last| {
            let shared = last
                .take()
                .filter(|kind| **kind == *text)
                .unwrap_or_else(|| text.into());
            last.set(Some(Rc::clone(&shared)));
            Self::Caller(shared)
        })
    }
}
impl core::ops::Deref for PendingKind {
    type Target = CStr;
    #[inline]
    fn deref(&self) -> &CStr {
        match self {
            Self::Editor(kind) => kind.name(),
            Self::Caller(kind) => kind,
        }
    }
}
impl PartialEq for PendingKind {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}
impl Eq for PendingKind {}
impl From<MessageKind> for PendingKind {
    #[inline]
    fn from(kind: MessageKind) -> Self {
        Self::Editor(kind)
    }
}

const EMPTY: u8 = 0;
const CALLER: u8 = u8::MAX;

/// A kind that waits for the next message.
///
/// Every message clears and sets one, and nearly every kind is one of the editor, so those are a code
/// in an atomic. Only the text of a caller needs a counted owner, which stays in `text` until the next
/// caller gives one.
pub(super) struct KindSlot {
    code: AtomicU8,
    text: &'static LocalKey<Cell<Option<Rc<CStr>>>>,
}
impl KindSlot {
    pub(super) const fn new(text: &'static LocalKey<Cell<Option<Rc<CStr>>>>) -> Self {
        Self {
            code: AtomicU8::new(EMPTY),
            text,
        }
    }

    #[inline]
    pub(super) fn clear(&self) {
        self.code.store(EMPTY, Ordering::Relaxed);
    }

    #[inline]
    pub(super) fn set_editor(&self, kind: MessageKind) {
        self.code.store(kind as u8 + 1, Ordering::Relaxed);
    }

    #[inline]
    pub(super) fn set(&self, kind: Option<PendingKind>) {
        match kind {
            None => self.clear(),
            Some(PendingKind::Editor(kind)) => self.set_editor(kind),
            Some(PendingKind::Caller(text)) => {
                self.text.set(Some(text));
                self.code.store(CALLER, Ordering::Relaxed);
            }
        }
    }

    pub(super) fn get(&self) -> Option<PendingKind> {
        match self.code.load(Ordering::Relaxed) {
            EMPTY => None,
            CALLER => self.text.with(|slot| {
                let text = slot.take();
                slot.set(text.clone());
                text.map(PendingKind::Caller)
            }),
            code => MessageKind::ALL
                .get(usize::from(code) - 1)
                .map(|kind| PendingKind::Editor(*kind)),
        }
    }
}

/// The id of the message that is being put together.
///
/// It outlives the call that chose it: a `nvim_echo()` without text leaves its id to the next message.
/// So a text is owned here, and what else nvim lets through by reference lasts for the call only.
#[derive(Clone)]
pub(super) enum MessageId {
    Object(ApiObject),
    Text(Rc<[u8]>),
}

impl MessageId {
    /// The id for a UI event; it borrows from `self`.
    pub(super) fn object(&self) -> ApiObject {
        match self {
            Self::Object(id) => *id,
            Self::Text(text) => ApiObject {
                kind: K_OBJECT_TYPE_STRING,
                data: ApiData {
                    string: ApiString {
                        data: text.as_ptr().cast_mut(),
                        size: text.len(),
                    },
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{KindSlot, PendingKind};
    use core::cell::Cell;
    use core::ffi::CStr;
    use reovim_base::message_kind::MessageKind;
    use std::rc::Rc;

    thread_local! {
        static TEXT: Cell<Option<Rc<CStr>>> = const { Cell::new(None) };
    }

    #[test]
    fn an_equal_caller_kind_is_shared_and_another_one_is_not() {
        let text = |kind: &PendingKind| match kind {
            PendingKind::Caller(text) => text.clone(),
            PendingKind::Editor(_) => unreachable!("a caller's kind"),
        };
        let first = PendingKind::caller(c"mine");
        let again = PendingKind::caller(c"mine");
        assert!(Rc::ptr_eq(&text(&first), &text(&again)));
        let other = PendingKind::caller(c"other");
        assert_eq!(&*other, c"other");
        assert_eq!(&*first, c"mine");
        assert_eq!(&*PendingKind::caller(c"mine"), c"mine");
        assert_eq!(&*PendingKind::caller(c""), c"");
    }

    #[test]
    fn a_slot_gives_back_what_was_set_until_it_is_cleared() {
        let slot = KindSlot::new(&TEXT);
        assert_eq!(slot.get(), None);
        for kind in MessageKind::ALL {
            slot.set(Some((*kind).into()));
            assert_eq!(slot.get().as_deref(), Some(kind.name()));
        }
        let text = PendingKind::Caller(c"mine".into());
        slot.set(Some(text.clone()));
        assert_eq!(slot.get(), Some(text.clone()));
        assert_eq!(slot.get(), Some(text));
        slot.clear();
        assert_eq!(slot.get(), None);
        slot.set(Some(MessageKind::Emsg.into()));
        assert_eq!(slot.get().as_deref(), Some(c"emsg"));
        slot.set(None);
        assert_eq!(slot.get(), None);
    }

    #[test]
    fn a_caller_that_names_a_kind_of_the_editor_means_that_kind() {
        assert_eq!(
            PendingKind::Caller(c"verbose".into()),
            PendingKind::from(MessageKind::Verbose)
        );
    }
}
