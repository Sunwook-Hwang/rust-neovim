//! The argument lists: the global one, and the ones that `:arglocal` makes for windows.
//!
//! A window holds the name of its list (nvim's `w_alist`) and shares it with the windows that are
//! split from it. It does not own the list: the lists are kept here, a local one until the last window
//! lets go of it, and a name that is not kept here names no list.
use core::cell::{Cell, Ref, RefCell};
use core::ffi::CStr;
use core::num::NonZeroI64;
use core::ops::{Deref, Range};
use std::ffi::CString;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use crate::buffer_store::BufferNumber;
use crate::option_text::LentText;
use crate::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut, buf, win};
use crate::{editor_globals, live_state};

/// One argument (nvim's `aentry_T`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Argument {
    name: CString,
    number: i32,
}

impl Argument {
    /// `number` is the buffer of the argument, 0 while it has none.
    pub fn new(name: CString, number: i32) -> Self {
        Self { name, number }
    }

    pub fn number(&self) -> i32 {
        self.number
    }

    /// The name as it was given.
    pub fn given_name(&self) -> &CStr {
        &self.name
    }

    /// As nvim's `buflist_findnr()`: number 0 means the alternate buffer.
    fn buffer<'a>(&self) -> Option<LiveBuffer<'a>> {
        let number = if self.number == 0 {
            live_state::current_window().map_or(0, |window| window.read(win::ALT_FNUM))
        } else {
            self.number
        };
        BufferNumber::from(number).get()
    }

    /// The name of the buffer, which can have changed, or the given name without one.
    pub fn shown_name(&self) -> LentText<'_> {
        self.buffer()
            .and_then(|buffer| buffer.read_cstr(buf::FNAME))
            .map_or(LentText::Given(&self.name), LentText::Kept)
    }
}

/// nvim's `alist_T`. Autocommands can run while a list changes, so nothing borrows it for longer than
/// one of the calls below.
pub struct ArgList {
    places: RefCell<Vec<Argument>>,
    /// How many of the places count, all but those of an open gap.
    count: Cell<i32>,
    /// The windows that use the list.
    refs: Cell<i32>,
    id: i32,
}

/// Names an argument list: its id and one, so that a blank field names none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct ArgListName(NonZeroI64);

impl ArgList {
    fn new(id: i32, refs: i32) -> Self {
        Self {
            places: RefCell::new(Vec::new()),
            count: Cell::new(0),
            refs: Cell::new(refs),
            id,
        }
    }

    /// Lets `change` have the places; all of them count after it.
    fn change<R>(&self, change: impl FnOnce(&mut Vec<Argument>) -> R) -> R {
        let mut places = self.places.borrow_mut();
        let result = change(&mut places);
        self.count.set(places.len() as i32);
        result
    }

    pub fn id(&self) -> i32 {
        self.id
    }

    pub fn name(&self) -> ArgListName {
        ArgListName(NonZeroI64::new(i64::from(self.id) + 1).expect("ids count up from 0"))
    }

    /// The arguments that count.
    pub fn arguments(&self) -> Ref<'_, [Argument]> {
        let count = self.count.get() as usize;
        Ref::map(self.places.borrow(), |places| &places[..count])
    }

    pub fn len(&self) -> i32 {
        self.count.get()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// What `read` makes of the argument at `index`, `None` when there is none.
    pub fn at<R>(&self, index: i32, read: impl FnOnce(&Argument) -> R) -> Option<R> {
        let index = usize::try_from(index).ok()?;
        self.arguments().get(index).map(read)
    }

    /// [`Argument::shown_name`] of the argument at `index`.
    pub fn shown_name(&self, index: i32) -> Option<CString> {
        self.at(index, |argument| argument.shown_name().to_owned())
    }

    pub fn clear(&self) {
        self.change(|places| *places = Vec::new());
    }

    pub fn push(&self, argument: Argument) {
        self.change(|places| places.push(argument));
    }

    /// Makes room for `count` arguments at `after`. Until [`Self::close_gap`] the list counts as many
    /// arguments as before, and a place of the gap shows the argument that was there, as nvim does: an
    /// autocommand for a new buffer can look at the list.
    pub fn open_gap(&self, after: usize, count: usize) {
        let mut places = self.places.borrow_mut();
        let gap: Vec<_> = (after..after + count)
            .map(|place| {
                let empty = || Argument::new(CString::default(), 0);
                places.get(place).cloned().unwrap_or_else(empty)
            })
            .collect();
        places.splice(after..after, gap);
    }

    pub fn close_gap(&self) {
        self.change(|_| ());
    }

    /// Names the argument at `place`, which can be one that does not count yet.
    pub fn set_name(&self, place: usize, name: CString) {
        if let Some(argument) = self.places.borrow_mut().get_mut(place) {
            argument.name = name;
        }
    }

    pub fn set_number(&self, place: usize, number: i32) {
        if let Some(argument) = self.places.borrow_mut().get_mut(place) {
            argument.number = number;
        }
    }

    pub fn remove(&self, range: Range<usize>) {
        self.change(|places| drop(places.drain(range)));
    }

    /// Changes every name with `change`.
    pub fn rename(&self, change: impl Fn(&CStr) -> CString) {
        for argument in self.places.borrow_mut().iter_mut() {
            argument.name = change(&argument.name);
        }
    }
}

std::thread_local! {
    /// The list with id 0. Never dropped, like the others.
    static GLOBAL: ManuallyDrop<Rc<ArgList>> = ManuallyDrop::new(Rc::new(ArgList::new(0, 0)));
    /// The local lists. Never dropped: the process ends with them in place.
    static LOCAL: RefCell<ManuallyDrop<Vec<Rc<ArgList>>>> =
        const { RefCell::new(ManuallyDrop::new(Vec::new())) };
}

/// An argument list in use. It stays readable when its last window lets go of it meanwhile.
#[derive(Clone)]
pub struct Args(Rc<ArgList>);

impl Deref for Args {
    type Target = ArgList;

    fn deref(&self) -> &ArgList {
        &self.0
    }
}

impl PartialEq for Args {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl Args {
    pub fn global() -> Self {
        Self(GLOBAL.with(|list| Rc::clone(list)))
    }

    pub fn is_global(&self) -> bool {
        self.id == 0
    }

    /// Makes an empty list with the next id for one window.
    pub fn new_local() -> Self {
        let id = editor_globals::max_alist_id() + 1;
        editor_globals::set_max_alist_id(id);
        let list = Rc::new(ArgList::new(id, 1));
        LOCAL.with_borrow_mut(|lists| lists.push(Rc::clone(&list)));
        Self(list)
    }

    /// The list with this name, `None` for a local one that is gone.
    pub fn find(name: ArgListName) -> Option<Self> {
        let global = Self::global();
        if name == global.name() {
            return Some(global);
        }
        LOCAL.with_borrow(|lists| {
            let list = lists.iter().find(|list| list.name() == name)?;
            Some(Self(Rc::clone(list)))
        })
    }

    /// Counts one more window.
    pub fn share(&self) {
        self.refs.set(self.refs.get() + 1);
    }

    /// Counts one window less. `true` when it was the last one, and the list is gone. The global list
    /// stays.
    pub fn release(&self) -> bool {
        if self.is_global() {
            return false;
        }
        self.refs.set(self.refs.get() - 1);
        let gone = self.refs.get() <= 0;
        if gone {
            LOCAL.with_borrow_mut(|lists| lists.retain(|list| !Rc::ptr_eq(list, &self.0)));
        }
        gone
    }
}

impl LiveWindow<'_> {
    /// The argument list of the window.
    pub fn args(self) -> Option<Args> {
        self.read(win::ALIST).and_then(Args::find)
    }

    /// How many arguments the list of the window has.
    pub fn arg_count(self) -> i32 {
        self.args().map_or(0, |list| list.len())
    }
}

impl LiveWindowMut<'_> {
    /// Gives the window `args`, whose windows the caller counts.
    pub fn set_args(&mut self, args: &Args) {
        self.write(win::ALIST, Some(args.name()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Argument {
        Argument::new(CString::new(name).unwrap(), -1)
    }

    fn names(list: &ArgList) -> Vec<String> {
        let read = |argument: &Argument| argument.given_name().to_str().unwrap().to_owned();
        list.arguments().iter().map(read).collect()
    }

    #[test]
    fn a_gap_shows_the_old_arguments_until_it_is_closed() {
        let list = ArgList::new(0, 0);
        for name in ["a", "b", "c"] {
            list.push(named(name));
        }
        list.open_gap(1, 3);
        assert_eq!(names(&list), ["a", "b", "c"]);
        list.set_name(1, c"x".to_owned());
        assert_eq!(names(&list), ["a", "x", "c"]);
        list.set_name(2, c"y".to_owned());
        list.set_name(3, c"z".to_owned());
        list.set_number(3, 7);
        assert_eq!(list.len(), 3);
        list.close_gap();
        assert_eq!(names(&list), ["a", "x", "y", "z", "b", "c"]);
        assert_eq!(list.at(3, Argument::number), Some(7));
        list.remove(1..4);
        assert_eq!(names(&list), ["a", "b", "c"]);
        assert_eq!(list.at(3, Argument::number), None);
        assert_eq!(list.at(-1, Argument::number), None);
    }

    #[test]
    fn a_local_list_is_found_until_its_last_window_lets_go() {
        let list = Args::new_local();
        let name = list.name();
        assert!(!list.is_global() && list != Args::global());
        assert!(Args::find(name).is_some_and(|found| found == list));
        list.share();
        assert!(!list.release());
        assert!(list.release());
        assert!(Args::find(name).is_none());
        assert!(Args::global().is_global() && Args::find(Args::global().name()).is_some());
        assert!(!Args::global().release());
    }
}
