//! The argument lists: the global one, and the ones that `:arglocal` makes for windows.
//!
//! A window holds the address of its list (nvim's `w_alist`) and shares it with the windows that are
//! split from it. It does not own the list: the local lists are kept here until the last window lets
//! go of them, and an address that is not kept here names no list.
use core::cell::{Cell, Ref, RefCell};
use core::ffi::{CStr, c_void};
use core::ops::{Deref, Range};
use std::ffi::CString;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use crate::buffer_store::BufferNumber;
use crate::option_text::LentText;
use crate::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut, buf, win};
use crate::{editor_globals, globals_retired, live_state};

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
    /// How many of the places count, all but those of an open gap. The window code reads it through
    /// `alist::COUNT`.
    count: Cell<i32>,
    /// The windows that use the list. `win_init()` adds to it through `alist::REFS`.
    refs: Cell<i32>,
    id: i32,
}

/// Where the fields for `typed_refs::alist` are in an [`ArgList`].
pub(crate) const COUNT_OFFSET: usize = core::mem::offset_of!(ArgList, count);
pub(crate) const REFS_OFFSET: usize = core::mem::offset_of!(ArgList, refs);

impl ArgList {
    pub(crate) const fn new(id: i32, refs: i32) -> Self {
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
    /// The local lists. Never dropped: the process ends with them in place.
    static LOCAL: RefCell<ManuallyDrop<Vec<Rc<ArgList>>>> =
        const { RefCell::new(ManuallyDrop::new(Vec::new())) };
}

fn global() -> &'static ArgList {
    // SAFETY: the global list is never moved or freed, and only its cells change.
    unsafe { &*globals_retired::global_alist.get() }
}

/// An argument list in use. It stays readable when its last window lets go of it meanwhile.
#[derive(Clone)]
pub struct Args(Option<Rc<ArgList>>);

impl Deref for Args {
    type Target = ArgList;

    fn deref(&self) -> &ArgList {
        self.0.as_deref().unwrap_or_else(|| global())
    }
}

impl PartialEq for Args {
    fn eq(&self, other: &Self) -> bool {
        core::ptr::eq(&raw const **self, &raw const **other)
    }
}

impl Args {
    pub fn global() -> Self {
        Self(None)
    }

    pub fn is_global(&self) -> bool {
        self.0.is_none()
    }

    /// Makes an empty list with the next id for one window.
    pub fn new_local() -> Self {
        let id = editor_globals::max_alist_id() + 1;
        editor_globals::set_max_alist_id(id);
        let list = Rc::new(ArgList::new(id, 1));
        LOCAL.with_borrow_mut(|lists| lists.push(Rc::clone(&list)));
        Self(Some(list))
    }

    fn address(&self) -> *const c_void {
        core::ptr::from_ref::<ArgList>(self).cast()
    }

    /// The list that a window names with `address`.
    pub fn find(address: *const c_void) -> Option<Self> {
        if address == Self::global().address() {
            return Some(Self::global());
        }
        LOCAL.with_borrow(|lists| {
            let list = lists
                .iter()
                .find(|list| Rc::as_ptr(list).cast() == address)?;
            Some(Self(Some(Rc::clone(list))))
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
            let address = self.address();
            LOCAL.with_borrow_mut(|lists| {
                lists.retain(|list| Rc::as_ptr(list).cast() != address);
            });
        }
        gone
    }
}

impl LiveWindow<'_> {
    /// The argument list of the window.
    pub fn args(self) -> Option<Args> {
        Args::find(self.read(win::ALIST))
    }

    /// How many arguments the list of the window has.
    pub fn arg_count(self) -> i32 {
        self.args().map_or(0, |list| list.len())
    }
}

impl LiveWindowMut<'_> {
    /// Gives the window `args`, whose windows the caller counts.
    pub fn set_args(&mut self, args: &Args) {
        self.write(win::ALIST, args.address().cast_mut());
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
        let address = list.address();
        assert!(!list.is_global() && list != Args::global());
        assert!(Args::find(address).is_some_and(|found| found == list));
        list.share();
        assert!(!list.release());
        assert!(list.release());
        assert!(Args::find(address).is_none());
        assert!(Args::find(core::ptr::null()).is_none());
        assert!(!Args::global().release());
    }
}
