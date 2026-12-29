//! What a container holds: script code can change it while somebody reads it.

use core::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

/// The values or items of a container.
pub trait Content: Default {
    /// A copy with values of its own, for a change while somebody still reads the content as it was.
    fn copied(&self) -> Self;
}

impl Content for Vec<u8> {
    fn copied(&self) -> Self {
        self.clone()
    }
}

enum State<T> {
    /// Nobody reads it.
    Own(T),
    /// It was read with [`Kept::read`], and may still be.
    Shared(Rc<T>),
}

/// The content of a container, behind a cell: everyone who has the container can change it.
///
/// There are two ways to read. [`Self::look`] and [`Self::change`] borrow the cell and end the editor
/// when they meet: nothing that evaluates, prints a message or calls back runs before the borrow ends.
/// Whoever needs that takes [`Self::read`] instead, which borrows nothing: a change meanwhile goes to a
/// copy, one for the whole time of the read, and the reader keeps what it saw.
pub struct Kept<T>(RefCell<State<T>>);

impl<T: Default> Default for Kept<T> {
    #[inline]
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T> Kept<T> {
    #[inline]
    pub const fn new(content: T) -> Self {
        Self(RefCell::new(State::Own(content)))
    }

    /// The content for a short look.
    #[inline(always)]
    pub fn look(&self) -> Ref<'_, T> {
        Ref::map(self.0.borrow(), |state| match state {
            State::Own(content) => content,
            State::Shared(content) => content,
        })
    }
}

/// The content of a [`Kept`] while it is read, in one of the two ways.
pub enum Reading<'a, T> {
    Look(Ref<'a, T>),
    AsItWas(Rc<T>),
}

impl<T> core::ops::Deref for Reading<'_, T> {
    type Target = T;

    #[inline]
    fn deref(&self) -> &T {
        match self {
            Self::Look(content) => content,
            Self::AsItWas(content) => content,
        }
    }
}

impl<T: Content> Kept<T> {
    /// The content for a reader that knows how long it reads: [`Self::look`] when that is `short`, else
    /// [`Self::read`].
    #[inline]
    pub fn reading(&self, short: bool) -> Reading<'_, T> {
        if short {
            Reading::Look(self.look())
        } else {
            Reading::AsItWas(self.read())
        }
    }

    /// The content as it is now, for a reader that may run anything.
    pub fn read(&self) -> Rc<T> {
        let state = &mut *self.0.borrow_mut();
        let content = match state {
            State::Shared(content) => return Rc::clone(content),
            State::Own(content) => Rc::new(core::mem::take(content)),
        };
        *state = State::Shared(Rc::clone(&content));
        content
    }

    /// The content for a change.
    #[inline(always)]
    pub fn change(&self) -> RefMut<'_, T> {
        RefMut::map(self.0.borrow_mut(), |state| {
            if let State::Shared(_) = state {
                own(state);
            }
            match state {
                State::Own(content) => content,
                State::Shared(_) => unreachable!("it was made its own"),
            }
        })
    }

    /// Takes the content and leaves an empty one.
    #[inline]
    pub fn take(&self) -> T {
        core::mem::take(&mut *self.change())
    }

    /// Empties this, for a container that gives its content up. `None` when somebody still reads the
    /// content, who gives it up at the end.
    #[inline]
    pub fn give_up(&self) -> Option<T> {
        match self.0.replace(State::Own(T::default())) {
            State::Own(content) => Some(content),
            State::Shared(content) => Rc::into_inner(content),
        }
    }
}

/// Takes the content back from its readers. The last one of them has already gone, nearly always.
#[cold]
fn own<T: Content>(state: &mut State<T>) {
    if let State::Shared(shared) = core::mem::replace(state, State::Own(T::default())) {
        *state = State::Own(Rc::try_unwrap(shared).unwrap_or_else(|shared| shared.copied()));
    }
}

#[cfg(test)]
mod tests {
    use super::{Content, Kept};
    use std::cell::Cell;

    thread_local! {
        static COPIES: Cell<usize> = const { Cell::new(0) };
    }

    #[derive(Default, PartialEq, Debug)]
    struct Text(String);

    impl Content for Text {
        fn copied(&self) -> Self {
            COPIES.set(COPIES.get() + 1);
            Self(self.0.clone())
        }
    }

    #[test]
    fn a_reader_keeps_what_it_saw_and_many_changes_cost_one_copy() {
        let kept = Kept::new(Text("a".into()));
        kept.change().0.push('b');
        assert_eq!(COPIES.get(), 0);
        let (first, second) = (kept.read(), kept.read());
        for _ in 0..100 {
            kept.change().0.push('c');
        }
        assert_eq!(COPIES.get(), 1);
        assert_eq!((first.0.as_str(), second.0.as_str()), ("ab", "ab"));
        assert_eq!(kept.look().0.len(), 102);
        drop(kept.read());
        kept.change().0.clear();
        assert_eq!(COPIES.get(), 1);
        assert_eq!(kept.take(), Text(String::new()));
    }
}
