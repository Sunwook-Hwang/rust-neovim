//! Quickfix stacks and the places for lists in them.
//!
//! The global stack is made at startup. A location stack lives in a table and has a number; the
//! windows that show it or belong to it keep that number, and the stack goes when the last one has
//! let go of it. While a quickfix command runs, a stack that no window keeps any more stays until
//! the outermost command has ended.
use super::{Entry, List, ListContents, adjusted_current_after_pop, dummy, next_list_id};
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
    mem::ManuallyDrop,
};
use reovim_state::typed_refs::{Field, LiveWindow, LiveWindowMut, WindowTag, win};
use std::{collections::BTreeMap, rc::Rc};

/// The number of the location stack of a window, 0 without one.
pub(super) const WIN_LLIST: Field<WindowTag, usize> = win::LLIST;

/// A place in a stack, and the list that is in it now. When a stack makes room its lists move to
/// other places: a command that works on a place goes on with the list that is there then.
#[derive(Clone, Default)]
pub(super) struct ListHandle(Rc<RefCell<List>>);

impl ListHandle {
    /// Runs `f` on the list. `f` runs no user code: that could come back to this list.
    pub(super) fn with<R>(&self, f: impl FnOnce(&mut List) -> R) -> R {
        f(&mut self.0.borrow_mut())
    }

    pub(super) fn is(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub(super) fn key(&self, mark: EntryMark) -> EntryKey {
        EntryKey {
            list: self.clone(),
            mark,
        }
    }
}

/// An entry of a list as a number that can be checked: a list only grows, until all of it goes.
#[derive(Clone, Copy)]
pub(super) struct EntryMark {
    id: u32,
    freed: u32,
    pub(super) at: usize,
}

impl EntryMark {
    pub(super) fn new(list: &List, at: usize) -> Self {
        Self {
            id: list.id,
            freed: list.freed,
            at,
        }
    }

    pub(super) fn is_in(self, list: &List) -> bool {
        list.id == self.id && list.freed == self.freed && self.at < list.entries.len()
    }
}

/// An entry that a command goes back to after it has run user code. That code can free or replace
/// the list, so each use checks that the entry is still there.
#[derive(Clone)]
pub(super) struct EntryKey {
    list: ListHandle,
    pub(super) mark: EntryMark,
}

impl EntryKey {
    pub(super) fn is_there(&self) -> bool {
        self.list.with(|list| self.mark.is_in(list))
    }

    pub(super) fn with<R>(&self, f: impl FnOnce(&mut Entry) -> R) -> Option<R> {
        self.list.with(|list| {
            self.mark
                .is_in(list)
                .then(|| f(&mut list.entries[self.mark.at]))
        })
    }

    pub(super) fn make_current(&self, index: i32) {
        self.list.with(|list| {
            if self.mark.is_in(list) {
                list.current = self.mark.at;
                list.index = index;
            }
        });
    }
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StackKind {
    /// Global quickfix stack (`:cexpr`, `:copen`, etc.).
    Global = 0,
    /// Window-local location list stack (`:lexpr`, `:lopen`, etc.).
    Location = 1,
    /// A stack that only one command uses.
    Scratch = 2,
}

/// The lists of `:colder` and `:cnewer`. Code that a command starts can come back to the same stack,
/// so every method takes it shared.
pub struct Stack {
    pub(super) kind: StackKind,
    /// What the windows keep of a location stack; 0 for every other stack.
    pub(super) number: usize,
    /// How many windows keep the number.
    refs: Cell<i32>,
    pub(super) count: Cell<i32>,
    pub(super) current: Cell<i32>,
    pub(super) capacity: Cell<i32>,
    /// The buffer that shows the current list, 0 without one.
    pub(super) buffer: Cell<i32>,
    /// The first `capacity` places are in use.
    lists: RefCell<Vec<ListHandle>>,
}

impl Stack {
    fn with_capacity(kind: StackKind, number: usize, capacity: i32) -> Self {
        let mut lists = Vec::new();
        lists.resize_with(capacity.max(0) as usize, ListHandle::default);
        Self {
            kind,
            number,
            refs: Cell::new(i32::from(kind != StackKind::Global)),
            count: Cell::new(0),
            current: Cell::new(0),
            capacity: Cell::new(capacity),
            buffer: Cell::new(0),
            lists: RefCell::new(lists),
        }
    }

    pub(super) fn new_scratch() -> Self {
        Self::with_capacity(StackKind::Scratch, 0, 1)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.count.get() <= 0
    }

    /// Runs `f` on the list in the place `index`, whether or not the place is filled.
    pub(super) fn with_list<R>(&self, index: i32, f: impl FnOnce(&mut List) -> R) -> Option<R> {
        let index = usize::try_from(index).ok()?;
        if index >= self.capacity.get().max(0) as usize {
            return None;
        }
        self.lists.borrow().get(index).map(|place| place.with(f))
    }

    pub(super) fn with_current<R>(&self, f: impl FnOnce(&mut List) -> R) -> Option<R> {
        self.with_list(self.current.get(), f)
    }

    /// The place `index`, whether or not it is filled.
    pub(super) fn place(&self, index: i32) -> Option<ListHandle> {
        let index = usize::try_from(index).ok()?;
        (index < self.capacity.get().max(0) as usize)
            .then(|| self.lists.borrow().get(index).cloned())
            .flatten()
    }

    pub(super) fn current_place(&self) -> Option<ListHandle> {
        self.place(self.current.get())
    }

    pub(super) fn is_current(&self, list: &ListHandle) -> bool {
        self.index_of(list) == Some(self.current.get())
    }

    /// Whether there is no current list or it has no entries.
    pub(super) fn has_no_entries(&self) -> bool {
        self.current.get() >= self.count.get()
            || self.with_current(|list| list.is_empty()).unwrap_or(true)
    }

    pub(super) fn current_id(&self) -> u32 {
        self.with_current(|list| list.id).unwrap_or(0)
    }

    pub(super) fn index_of(&self, list: &ListHandle) -> Option<i32> {
        let at = self
            .lists
            .borrow()
            .iter()
            .position(|place| place.is(list))?;
        i32::try_from(at).ok()
    }

    pub(super) fn index_of_id(&self, id: u32) -> Option<i32> {
        (0..self.count.get()).find(|&at| self.with_list(at, |list| list.id == id) == Some(true))
    }

    /// Makes the list `id` the current one.
    pub(super) fn restore(&self, id: u32) -> bool {
        if self.with_current(|list| list.id == id) == Some(true) {
            return true;
        }
        let Some(index) = self.index_of_id(id) else {
            return false;
        };
        self.current.set(index);
        true
    }

    /// Runs `f` on the lists in the first `count` places until it gives true, and says whether it did.
    pub(super) fn any_list(&self, count: i32, mut f: impl FnMut(&mut List) -> bool) -> bool {
        let count = count.min(self.capacity.get()).max(0) as usize;
        let lists = self.lists.borrow();
        lists.iter().take(count).any(|place| place.with(&mut f))
    }

    pub(super) fn clear_lists(&self) {
        for place in &*self.lists.borrow() {
            place.with(|list| list.clear());
        }
    }

    /// Frees the first list and moves each of the others one place down.
    fn move_lists_down(&self) {
        let lists = self.lists.borrow();
        let places = &lists[..self.capacity.get().max(0) as usize];
        if let Some(first) = places.first() {
            first.with(|list| list.clear());
        }
        for pair in places.windows(2) {
            pair[0].with(|to| pair[1].with(|from| core::mem::swap(to, from)));
        }
    }

    /// Frees the first list. The others stay in their places, the places move.
    fn drop_oldest_place(&self) {
        let mut lists = self.lists.borrow_mut();
        lists[0].with(|list| list.clear());
        lists.rotate_left(1);
        self.count.set(self.count.get() - 1);
        self.current.set(adjusted_current_after_pop(
            self.current.get(),
            self.count.get(),
        ));
    }

    /// Frees the lists after the current one and makes a new current list with `title`.
    pub(super) fn new_list(&self, title: Option<&CStr>) {
        while self.count.get() > self.current.get() + 1 {
            self.count.set(self.count.get() - 1);
            self.with_list(self.count.get(), |list| list.clear());
        }
        if self.count.get() == self.capacity.get() {
            self.move_lists_down();
            self.current.set(self.count.get() - 1);
        } else {
            self.current.set(self.count.get());
            self.count.set(self.count.get() + 1);
        }
        self.with_current(|list| {
            list.clear();
            **list = ListContents {
                kind: self.kind as i32,
                id: next_list_id(),
                ..ListContents::default()
            };
            list.set_title(title);
        });
    }

    /// Changes how many lists the stack can hold; the oldest go first.
    pub(super) fn resize(&self, capacity: i32) -> bool {
        if capacity == self.capacity.get() {
            return false;
        }
        while capacity < self.count.get() {
            self.drop_oldest_place();
        }
        let mut lists = self.lists.borrow_mut();
        let places = lists.len().max(capacity.max(0) as usize);
        lists.resize_with(places, ListHandle::default);
        self.capacity.set(capacity);
        true
    }
}

struct Stacks {
    global: RefCell<Option<Rc<Stack>>>,
    location: RefCell<BTreeMap<usize, Rc<Stack>>>,
    last_number: Cell<usize>,
    /// Numbers that windows let go of while a command was running.
    released: RefCell<Vec<usize>>,
    /// How many quickfix commands run now, one inside the other.
    busy: Cell<i32>,
}

std::thread_local! {
    /// Never dropped: the lists own values of the editor, which are gone when the thread ends.
    static STACKS: ManuallyDrop<Stacks> = const {
        ManuallyDrop::new(Stacks {
            global: RefCell::new(None),
            location: RefCell::new(BTreeMap::new()),
            last_number: Cell::new(0),
            released: RefCell::new(Vec::new()),
            busy: Cell::new(0),
        })
    };
}

pub(super) fn make_global(capacity: i32) {
    let stack = Rc::new(Stack::with_capacity(StackKind::Global, 0, capacity));
    STACKS.with(|stacks| stacks.global.replace(Some(stack)));
}

pub(super) fn global_if_made() -> Option<Rc<Stack>> {
    STACKS.with(|stacks| stacks.global.borrow().clone())
}

pub(super) fn global() -> Rc<Stack> {
    global_if_made().expect("the quickfix stack is made at startup")
}

/// The location stack with this number.
pub(super) fn location(number: usize) -> Option<Rc<Stack>> {
    if number == 0 {
        return None;
    }
    STACKS.with(|stacks| stacks.location.borrow().get(&number).cloned())
}

/// All location stacks, also those that only wait for the end of a command.
pub(super) fn all_locations() -> Vec<Rc<Stack>> {
    STACKS.with(|stacks| stacks.location.borrow().values().cloned().collect())
}

/// A new location stack that one window will keep.
pub(super) fn new_location(capacity: i32) -> Rc<Stack> {
    STACKS.with(|stacks| {
        let number = stacks.last_number.get() + 1;
        stacks.last_number.set(number);
        let stack = Rc::new(Stack::with_capacity(StackKind::Location, number, capacity));
        stacks.location.borrow_mut().insert(number, stack.clone());
        stack
    })
}

/// Makes one more window keep the location stack `stack`.
pub(super) fn keep(window: &mut LiveWindowMut<'_>, field: Field<WindowTag, usize>, stack: &Stack) {
    window.write(field, stack.number);
    stack.refs.set(stack.refs.get().wrapping_add(1));
}

/// Lets a window go of the location stack in `field`.
pub(super) fn let_go(window: &mut LiveWindowMut<'_>, field: Field<WindowTag, usize>) {
    let number = window.as_ref().read(field);
    window.write(field, 0);
    release(number);
}

/// Takes one reference from the location stack `number`; the last one frees it.
pub(super) fn release(number: usize) {
    let Some(stack) = location(number) else {
        return;
    };
    if busy() > 0 {
        STACKS.with(|stacks| stacks.released.borrow_mut().push(number));
        return;
    }
    stack.refs.set(stack.refs.get() - 1);
    if stack.refs.get() < 1 {
        dummy::wipe_stack(&stack);
        STACKS.with(|stacks| stacks.location.borrow_mut().remove(&number));
        stack.clear_lists();
    }
}

pub(super) fn busy() -> i32 {
    STACKS.with(|stacks| stacks.busy.get())
}

/// A quickfix command starts: location stacks stay until [`leave`].
pub(super) fn enter() {
    STACKS.with(|stacks| stacks.busy.set(stacks.busy.get() + 1));
    super::retired::enter_name_cache();
}

/// A quickfix command ends. The outermost one frees the location stacks that were let go.
pub(super) fn leave() {
    super::retired::leave_name_cache();
    let left = STACKS.with(|stacks| {
        stacks.busy.set(stacks.busy.get() - 1);
        stacks.busy.get()
    });
    if left == 0 {
        while let Some(number) = STACKS.with(|stacks| stacks.released.borrow_mut().pop()) {
            release(number);
        }
    }
}

/// The number of the location stack that belongs to the window, 0 without one.
pub(super) fn of_window(window: LiveWindow<'_>) -> usize {
    window.read(WIN_LLIST)
}

/// The number of the location stack that the window shows, 0 for every other window.
pub(super) fn shown_in(window: LiveWindow<'_>) -> usize {
    window.read(win::LLIST_REF)
}

#[cfg(test)]
mod tests {
    use super::{Entry, EntryMark, Stack, StackKind};

    fn stack_of(ids: core::ops::Range<u32>, capacity: i32) -> Stack {
        let stack = Stack::with_capacity(StackKind::Global, 0, capacity);
        for id in ids {
            add(&stack, id);
        }
        stack
    }

    fn add(stack: &Stack, id: u32) {
        stack.new_list(None);
        stack.with_current(|list| list.id = id).expect("a list");
    }

    fn ids(stack: &Stack) -> Vec<u32> {
        let mut ids = Vec::new();
        stack.any_list(stack.count.get(), |list| {
            ids.push(list.id);
            false
        });
        ids
    }

    #[test]
    fn a_list_is_found_and_restored_by_its_id() {
        let stack = stack_of(1..4, 3);
        assert!(!stack.is_empty());
        assert_eq!(ids(&stack), [1, 2, 3]);
        assert_eq!(stack.index_of_id(1), Some(0));
        assert_eq!(stack.index_of_id(99), None);
        assert!(stack.restore(2));
        assert_eq!((stack.current.get(), stack.current_id()), (1, 2));
        assert!(!stack.restore(99));
        assert_eq!(stack.current.get(), 1);
        assert!(stack.has_no_entries());
        stack.with_current(|list| list.push(Entry::default()));
        assert!(!stack.has_no_entries());
    }

    /// The first place of an empty stack can be read (Bug #47).
    #[test]
    fn an_empty_stack_has_places() {
        let stack = Stack::with_capacity(StackKind::Global, 0, 2);
        assert!(stack.is_empty() && stack.has_no_entries());
        assert!(stack.current_place().is_some());
        assert!(stack.place(1).is_some());
        assert!(stack.place(-1).is_none() && stack.place(2).is_none());
        assert!(stack.restore(0));
        assert!(!stack.restore(42));
    }

    #[test]
    fn a_new_list_on_a_full_stack_takes_the_place_of_the_last_one() {
        let stack = stack_of(1..4, 3);
        let place = stack.current_place().expect("a place");
        let key = place.key(place.with(|list| {
            list.push(Entry::default());
            EntryMark::new(list, 0)
        }));
        assert!(key.is_there());
        add(&stack, 4);
        assert_eq!(ids(&stack), [2, 3, 4]);
        assert!(stack.is_current(&place));
        assert!(!key.is_there());
    }

    #[test]
    fn a_smaller_stack_keeps_the_places_of_its_lists() {
        let stack = stack_of(1..5, 4);
        let (first, last) = (stack.place(0).expect("one"), stack.place(3).expect("one"));
        let key = last.key(last.with(|list| {
            list.push(Entry::default());
            EntryMark::new(list, 0)
        }));
        assert!(stack.resize(2));
        assert_eq!(ids(&stack), [3, 4]);
        assert!(stack.place(2).is_none());
        assert!(stack.is_current(&last));
        assert_eq!(stack.index_of(&last), Some(1));
        assert!(key.is_there());
        assert!(
            stack
                .index_of(&first)
                .is_some_and(|at| at >= stack.count.get())
        );
        last.with(|list| list.free_items());
        assert!(!key.is_there());
        assert!(stack.resize(9));
        assert!(stack.place(8).is_some());
        assert_eq!(ids(&stack), [3, 4]);
    }

    #[test]
    fn a_new_list_drops_the_newer_ones() {
        let stack = stack_of(1..5, 9);
        stack.current.set(1);
        add(&stack, 7);
        assert_eq!(ids(&stack), [1, 2, 7]);
        assert_eq!(stack.current.get(), 2);
    }
}
