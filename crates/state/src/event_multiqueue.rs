//! The queues of the event loop. What waits in them are calls, and a queue owns them until they run.
//!
//! A queue can be the child of another one. What is put into a child also has its place in the parent, so whoever
//! empties the parent runs the events of all its children in the order in which they came.
//!
//! A [`Queue`] is a handle that everybody may keep: the queue of a handle that was freed is empty and drops what is
//! put into it. All queues belong to the thread of the editor.
use core::{
    cell::RefCell,
    marker::PhantomData,
    num::NonZeroU64,
    sync::atomic::{AtomicUsize, Ordering},
};
use std::collections::VecDeque;

/// A call that waits. Without captured values it takes no memory of its own.
pub type Event = Box<dyn FnOnce()>;

/// How many places of events that a child gave away itself a parent keeps, beyond those that count.
const GONE_PLACES: usize = 64;
/// An empty queue keeps no more room than for so many events.
const KEPT_ROOM: usize = 1024;

/// How many events wait in all queues. At 0, as nearly always, no queue has to be looked up to know that it is
/// empty. Events that a thread leaves behind at its end still count: then the queues are looked up.
static WAITING: AtomicUsize = AtomicUsize::new(0);

#[inline(always)]
fn nothing_waits() -> bool {
    WAITING.load(Ordering::Relaxed) == 0
}

/// The handle of a queue: its slot in the lower half, and in the upper half which queue of this slot it is.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Queue {
    id: NonZeroU64,
    _of_this_thread: PhantomData<*const ()>,
}

enum Entry {
    Event(Event),
    /// The place of the event `number` of a child.
    OfChild(Queue, u64),
}

struct Waiting {
    parent: Option<Queue>,
    /// Told to a root when a child gets an event.
    on_put: Option<fn()>,
    entries: VecDeque<Entry>,
    /// The number of the first entry; every entry has the next one.
    first: u64,
    /// How many of `entries` still count.
    len: usize,
}

struct Slot {
    generation: u32,
    queue: Option<Waiting>,
}

struct Queues {
    slots: Vec<Slot>,
    free: Vec<u32>,
}

std::thread_local! {
    static QUEUES: RefCell<Queues> = const {
        RefCell::new(Queues {
            slots: Vec::new(),
            free: Vec::new(),
        })
    };
}

impl Queues {
    #[inline]
    fn get(&self, queue: Queue) -> Option<&Waiting> {
        let slot = self.slots.get(queue.slot())?;
        (slot.generation == queue.generation())
            .then_some(slot.queue.as_ref())
            .flatten()
    }

    #[inline]
    fn get_mut(&mut self, queue: Queue) -> Option<&mut Waiting> {
        let slot = self.slots.get_mut(queue.slot())?;
        (slot.generation == queue.generation())
            .then_some(slot.queue.as_mut())
            .flatten()
    }

    fn add(&mut self, parent: Option<Queue>, on_put: Option<fn()>) -> Queue {
        let slot = self.free.pop().unwrap_or_else(|| {
            self.slots.push(Slot {
                generation: 0,
                queue: None,
            });
            u32::try_from(self.slots.len() - 1).expect("fewer than 2^32 queues live at a time")
        });
        let place = &mut self.slots[slot as usize];
        // Never 0, so that the handle is not 0 either.
        place.generation = place.generation.wrapping_add(1).max(1);
        place.queue = Some(Waiting {
            parent,
            on_put,
            entries: VecDeque::new(),
            first: 0,
            len: 0,
        });
        Queue::new(place.generation, slot)
    }

    /// Takes `count` places away from the parent of a child that gave their events away itself.
    fn leave_parent(&mut self, parent: Option<Queue>, count: usize) {
        let Some(parent) = parent else {
            return;
        };
        let Some(waiting) = self.get_mut(parent) else {
            return;
        };
        waiting.len -= count;
        if waiting.len == 0 {
            waiting.clear();
        } else if waiting.entries.len() > 2 * waiting.len + GONE_PLACES {
            let entries = core::mem::take(&mut waiting.entries);
            let entries: VecDeque<Entry> = entries
                .into_iter()
                .filter(|entry| match entry {
                    Entry::Event(_) => true,
                    Entry::OfChild(child, number) => self.holds(*child, *number),
                })
                .collect();
            if let Some(waiting) = self.get_mut(parent) {
                waiting.entries = entries;
            }
        }
    }

    fn holds(&self, child: Queue, number: u64) -> bool {
        self.get(child)
            .is_some_and(|waiting| waiting.first <= number && waiting.len != 0)
    }

    /// Takes the first event of a queue.
    fn take(&mut self, queue: Queue) -> Option<Event> {
        loop {
            let waiting = self.get_mut(queue)?;
            if waiting.len == 0 {
                return None;
            }
            let entry = waiting.entries.pop_front()?;
            waiting.first += 1;
            let (child, number) = match entry {
                Entry::Event(event) => {
                    waiting.len -= 1;
                    let parent = waiting.parent;
                    waiting.let_room_go();
                    self.leave_parent(parent, 1);
                    WAITING.fetch_sub(1, Ordering::Relaxed);
                    return Some(event);
                }
                Entry::OfChild(child, number) => (child, number),
            };
            if !self.holds(child, number) {
                continue;
            }
            if let Some(waiting) = self.get_mut(queue) {
                waiting.len -= 1;
                waiting.let_room_go();
            }
            let waiting = self.get_mut(child)?;
            let Entry::Event(event) = waiting.entries.pop_front()? else {
                unreachable!("a child has no children")
            };
            waiting.first += 1;
            waiting.len -= 1;
            waiting.let_room_go();
            WAITING.fetch_sub(1, Ordering::Relaxed);
            return Some(event);
        }
    }
}

impl Waiting {
    fn clear(&mut self) {
        self.first += self.entries.len() as u64;
        self.entries.clear();
        self.let_room_go();
    }

    /// Gives the memory of a flood of events back.
    #[inline]
    fn let_room_go(&mut self) {
        if self.entries.capacity() > KEPT_ROOM && self.entries.is_empty() {
            self.entries = VecDeque::new();
        }
    }
}

impl Queue {
    fn new(generation: u32, slot: u32) -> Self {
        let id = NonZeroU64::new(u64::from(generation) << 32 | u64::from(slot))
            .expect("the generation is not 0");
        Self {
            id,
            _of_this_thread: PhantomData,
        }
    }

    #[inline]
    const fn slot(self) -> usize {
        self.id.get() as u32 as usize
    }

    #[inline]
    const fn generation(self) -> u32 {
        (self.id.get() >> 32) as u32
    }

    /// A queue without a parent. `on_put` is called when one of its children got an event.
    #[must_use]
    pub fn root(on_put: Option<fn()>) -> Self {
        QUEUES.with_borrow_mut(|queues| queues.add(None, on_put))
    }

    /// A child of `self`, which has no parent.
    #[must_use]
    pub fn child(self) -> Self {
        QUEUES.with_borrow_mut(|queues| {
            assert!(
                queues.get(self).is_none_or(|queue| queue.parent.is_none()),
                "a child has no children"
            );
            queues.add(Some(self), None)
        })
    }

    /// Ends the queue. The events that wait in it are dropped and do not run.
    pub fn free(self) {
        let freed = QUEUES.with_borrow_mut(|queues| {
            let slot = queues.slots.get_mut(self.slot())?;
            if slot.generation != self.generation() {
                return None;
            }
            let freed = slot.queue.take()?;
            queues.free.push(self.id.get() as u32);
            queues.leave_parent(freed.parent, freed.len);
            let events = freed.entries.iter();
            let events = events.filter(|entry| matches!(entry, Entry::Event(_)));
            WAITING.fetch_sub(events.count(), Ordering::Relaxed);
            Some(freed)
        });
        // What an event owns may use a queue when it goes.
        drop(freed);
    }

    /// Gives an empty queue another parent.
    pub fn set_parent(self, parent: Self) {
        QUEUES.with_borrow_mut(|queues| {
            if let Some(waiting) = queues.get_mut(self) {
                assert!(waiting.len == 0, "only an empty queue changes its parent");
                waiting.parent = Some(parent);
            }
        });
    }

    #[inline]
    #[must_use]
    pub fn is_empty(self) -> bool {
        nothing_waits() || self.has_none()
    }

    #[inline(never)]
    fn has_none(self) -> bool {
        QUEUES.with_borrow(|queues| queues.get(self).is_none_or(|queue| queue.len == 0))
    }

    /// Puts a call behind the others.
    #[inline]
    pub fn put(self, call: impl FnOnce() + 'static) {
        self.put_event(Box::new(call));
    }

    pub fn put_event(self, event: Event) {
        let put = QUEUES.with_borrow_mut(|queues| {
            let Some(waiting) = queues.get_mut(self) else {
                return Err(event);
            };
            let number = waiting.first + waiting.entries.len() as u64;
            waiting.entries.push_back(Entry::Event(event));
            waiting.len += 1;
            WAITING.fetch_add(1, Ordering::Relaxed);
            let parent = waiting.parent.and_then(|parent| queues.get_mut(parent));
            Ok(parent.and_then(|parent| {
                parent.entries.push_back(Entry::OfChild(self, number));
                parent.len += 1;
                parent.on_put
            }))
        });
        if let Ok(Some(on_put)) = put {
            on_put();
        }
    }

    /// Takes the first event out, to run it.
    #[must_use]
    pub fn take(self) -> Option<Event> {
        if nothing_waits() {
            return None;
        }
        QUEUES.with_borrow_mut(|queues| queues.take(self))
    }

    /// Runs the events until there is none, also those that come meanwhile, and says whether there was one.
    #[inline]
    pub fn run(self) -> bool {
        !self.is_empty() && self.run_events()
    }

    fn run_events(self) -> bool {
        let _script = reovim_base::own_work::Script::runs();
        while !reovim_base::late_error::waits()
            && let Some(event) = self.take()
        {
            event();
        }
        true
    }

    /// Drops the events that wait.
    pub fn purge(self) {
        while self.take().is_some() {}
    }
}

/// Puts `call` into `queue`; without a queue it runs now.
#[inline]
pub fn put_or_run(queue: Option<Queue>, call: impl FnOnce() + 'static) {
    match queue {
        Some(queue) => queue.put(call),
        None => call(),
    }
}

/// Puts one call into two queues: it runs for the one that comes first.
pub fn put_once(queues: [Queue; 2], call: impl FnOnce() + 'static) {
    let call = std::rc::Rc::new(core::cell::Cell::new(Some(call)));
    for queue in queues {
        let call = std::rc::Rc::clone(&call);
        queue.put(move || {
            if let Some(call) = call.take() {
                call();
            }
        });
    }
}

const _: () = assert!(size_of::<Option<Queue>>() == 8);

#[cfg(test)]
mod tests {
    use super::{Queue, put_once};
    use std::{cell::RefCell, rc::Rc};

    #[derive(Clone, Default)]
    struct Log(Rc<RefCell<Vec<u32>>>);
    impl Log {
        fn put(&self, queue: Queue, number: u32) {
            let log = self.clone();
            queue.put(move || log.0.borrow_mut().push(number));
        }
        fn taken(&self) -> Vec<u32> {
            self.0.take()
        }
    }

    #[test]
    fn a_parent_runs_the_events_of_its_children_in_the_order_they_came() {
        let log = Log::default();
        let root = Queue::root(None);
        let (a, b) = (root.child(), root.child());
        for (queue, number) in [(a, 1), (root, 2), (b, 3), (a, 4), (b, 5)] {
            log.put(queue, number);
        }
        b.take().expect("3 waits")();
        assert_eq!(log.taken(), [3]);
        root.run();
        assert_eq!(log.taken(), [1, 2, 4, 5]);
        assert!(a.is_empty() && b.is_empty() && root.is_empty());
    }

    #[test]
    fn events_of_a_freed_queue_are_dropped_and_do_not_run() {
        let log = Log::default();
        let root = Queue::root(None);
        let child = root.child();
        log.put(child, 1);
        log.put(root, 2);
        log.put(child, 3);
        assert_eq!(Rc::strong_count(&log.0), 4);
        child.free();
        assert_eq!(Rc::strong_count(&log.0), 2);
        let next = root.child();
        assert_ne!(next, child);
        log.put(child, 4);
        assert!(child.is_empty() && next.is_empty());
        root.run();
        assert_eq!(log.taken(), [2]);
        root.free();
        log.put(next, 5);
        next.run();
        assert_eq!(log.taken(), [5]);
    }

    #[test]
    fn a_child_that_moves_leaves_no_place_behind() {
        let log = Log::default();
        let (main, wait) = (Queue::root(None), Queue::root(None));
        let child = main.child();
        log.put(main, 1);
        log.put(child, 2);
        child.run();
        child.set_parent(wait);
        log.put(child, 3);
        main.run();
        assert_eq!(log.taken(), [2, 1]);
        assert!(!wait.is_empty());
        wait.run();
        assert_eq!(log.taken(), [3]);
    }

    #[test]
    fn a_parent_forgets_the_places_of_events_that_the_child_ran() {
        let root = Queue::root(None);
        let child = root.child();
        root.put(|| ());
        for _ in 0..10_000 {
            child.put(|| ());
            child.run();
        }
        let kept = super::QUEUES
            .with_borrow(|queues| queues.get(root).expect("the root lives").entries.len());
        assert!(kept <= super::GONE_PLACES + 3, "{kept} places");
        assert!(!root.is_empty());
        root.run();
        assert!(root.is_empty());
    }

    #[test]
    fn every_event_that_leaves_a_queue_is_counted() {
        // The other tests run at the same time: only the direction from here is known.
        let root = Queue::root(None);
        let child = root.child();
        for _ in 0..3 {
            root.put(|| ());
            child.put(|| ());
        }
        assert!(!super::nothing_waits() && !root.is_empty() && !child.is_empty());
        root.take().expect("6 wait")();
        child.take().expect("3 wait")();
        child.free();
        assert!(!super::nothing_waits() && !root.is_empty());
        assert!(root.run() && !root.run());
        assert!(root.take().is_none());
        root.free();
    }

    #[test]
    fn an_event_may_put_and_free_while_it_runs() {
        let log = Log::default();
        let root = Queue::root(None);
        let child = root.child();
        let inner = log.clone();
        child.put(move || {
            inner.put(root, 2);
            child.free();
        });
        log.put(child, 1);
        root.run();
        assert_eq!(log.taken(), [2]);
    }

    #[test]
    fn one_call_in_two_queues_runs_once() {
        let log = Log::default();
        let queues = [Queue::root(None), Queue::root(None)];
        let inner = log.clone();
        put_once(queues, move || inner.0.borrow_mut().push(1));
        queues[1].run();
        queues[0].run();
        assert_eq!(log.taken(), [1]);
    }
}
