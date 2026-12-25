//! Intrusive parent/child event queues, synchronized by the caller.
//! Counters retain the Native convention (including child registration).
use core::{cell::Cell, ffi::c_void, mem, ptr};

const ITEM_FREELIST_CAP: usize = 64;

/// The first `len` slots hold the cached nodes.
struct ItemFreelist {
    items: [Cell<Option<Box<Item>>>; ITEM_FREELIST_CAP],
    len: Cell<usize>,
}

impl ItemFreelist {
    const fn new() -> Self {
        Self {
            items: [const { Cell::new(None) }; ITEM_FREELIST_CAP],
            len: Cell::new(0),
        }
    }

    #[inline]
    fn pop(&self) -> Option<Box<Item>> {
        let last = self.len.get().checked_sub(1)?;
        self.len.set(last);
        self.items[last].take()
    }

    #[inline]
    fn push(&self, item: Box<Item>) {
        let len = self.len.get();
        if let Some(slot) = self.items.get(len) {
            slot.set(Some(item));
            self.len.set(len + 1);
        }
    }

    fn drain(&self) {
        while self.pop().is_some() {}
    }
}

std::thread_local! {
    static ITEM_FREELIST: ItemFreelist = const { ItemFreelist::new() };
}

#[inline]
fn alloc_item(data: Data, link: bool) -> Box<Item> {
    if let Ok(Some(item)) = ITEM_FREELIST.try_with(ItemFreelist::pop) {
        item.data.set(data);
        item.link.set(link);
        return item;
    }
    Box::new(Item {
        data: Cell::new(data),
        link: Cell::new(link),
        node: Node::new_unlinked(),
    })
}

#[inline]
fn free_item(item: Box<Item>) {
    let _ = ITEM_FREELIST.try_with(|fl| fl.push(item));
}

/// Release all cached `Item` nodes on the current thread's freelist.
/// Called during `reovim_event_teardown` (and automatically on thread exit via `Drop`).
pub fn drain_item_freelist() {
    let _ = ITEM_FREELIST.try_with(ItemFreelist::drain);
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Event {
    pub handler: Option<unsafe extern "C" fn(*mut *mut c_void)>,
    pub argv: [*mut c_void; 10],
}
#[repr(C)]
pub struct Node {
    pub next: Cell<*mut Node>,
    previous: Cell<*mut Node>,
}
impl Node {
    #[inline]
    const fn new_unlinked() -> Self {
        Self {
            next: Cell::new(ptr::null_mut()),
            previous: Cell::new(ptr::null_mut()),
        }
    }

    #[inline]
    fn init_self(&self) {
        let self_ptr = ptr::from_ref(self).cast_mut();
        self.next.set(self_ptr);
        self.previous.set(self_ptr);
    }
}
#[repr(C)]
pub struct Queue {
    parent: Cell<*mut Queue>,
    headtail: Node,
    on_put: Cell<Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>>,
    data: Cell<*mut c_void>,
    size: Cell<usize>,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct ItemData {
    event: Event,
    parent_item: *mut Item,
}
#[repr(C)]
union Data {
    queue: *mut Queue,
    item: ItemData,
}
impl Copy for Data {}
impl Clone for Data {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}
#[repr(C)]
pub struct Item {
    data: Cell<Data>,
    link: Cell<bool>,
    node: Node,
}
const _: () = {
    assert!(mem::size_of::<Node>() == mem::size_of::<[*mut Node; 2]>());
    assert!(mem::align_of::<Node>() == mem::align_of::<*mut Node>());
    assert!(mem::offset_of!(Node, next) == 0);
    assert!(mem::offset_of!(Node, previous) == mem::size_of::<*mut Node>());
    assert!(mem::size_of::<Cell<*mut Queue>>() == mem::size_of::<*mut Queue>());
    assert!(mem::size_of::<Cell<usize>>() == mem::size_of::<usize>());
    assert!(mem::size_of::<Cell<Data>>() == mem::size_of::<Data>());
    assert!(mem::size_of::<Cell<bool>>() == mem::size_of::<bool>());
};
#[repr(C)]
pub struct Multicast {
    event: Event,
    fired: bool,
    refcount: i32,
}
pub const NIL: Event = Event {
    handler: None,
    argv: [ptr::null_mut(); 10],
};
/// Sealed handle to a live, externally synchronized `Queue` whose intrusive
/// circular list and parent/child links are well-formed.
///
/// Holds `&'a Queue` whose fields are all `Cell`-wrapped (`UnsafeCell`),
/// permitting interior mutation and re-entrant `on_put` / event callbacks
/// without violating aliasing rules.
mod sealed {
    use core::ptr;

    #[derive(Clone, Copy)]
    pub(super) struct LiveQueue<'a>(&'a super::Queue);

    impl<'a> LiveQueue<'a> {
        /// # Safety
        /// `q` must point to a live, externally synchronized `Queue` with
        /// well-formed intrusive list and parent/child links for lifetime `'a`.
        #[inline]
        pub(super) unsafe fn from_raw(q: *mut super::Queue) -> Self {
            assert!(!q.is_null(), "multiqueue pointer must not be null");
            // SAFETY: Caller guarantees `q` is non-null, aligned, and points to a
            // live `Queue` for `'a`; all fields are `Cell`-wrapped.
            Self(unsafe { &*q })
        }

        #[inline]
        pub(super) fn get(self) -> &'a super::Queue {
            self.0
        }

        #[inline]
        pub(super) fn as_ptr(self) -> *mut super::Queue {
            ptr::from_ref(self.0).cast_mut()
        }
    }

    impl PartialEq for LiveQueue<'_> {
        #[inline]
        fn eq(&self, other: &Self) -> bool {
            ptr::eq(self.0, other.0)
        }
    }

    impl Eq for LiveQueue<'_> {}
}
use sealed::LiveQueue;

impl LiveQueue<'_> {
    #[inline]
    fn is_empty(self) -> bool {
        ptr::eq(self.get().headtail.next.get(), &self.get().headtail)
    }

    #[inline]
    fn len(self) -> usize {
        self.get().size.get()
    }

    #[inline]
    fn is_root(self) -> bool {
        self.get().parent.get().is_null()
    }

    #[inline]
    fn replace_parent(self, parent: Option<LiveQueue<'_>>) {
        assert!(self.is_empty());
        self.get()
            .parent
            .set(parent.map_or(ptr::null_mut(), LiveQueue::as_ptr));
    }
}

#[inline]
fn node_data(node: *mut Node) -> *mut Item {
    node.wrapping_byte_sub(mem::offset_of!(Item, node)).cast()
}

unsafe fn unlink(node: *mut Node) {
    // SAFETY: `node` is linked into a well-formed circular doubly-linked list.
    unsafe {
        let next = (*node).next.get();
        let prev = (*node).previous.get();
        (*prev).next.set(next);
        (*next).previous.set(prev);
    }
}

unsafe fn append(head: *mut Node, node: *mut Node) {
    // SAFETY: `head` is a live circular list sentinel and `node` is a writable unlinked node.
    unsafe {
        let prev = (*head).previous.get();
        (*node).next.set(head);
        (*node).previous.set(prev);
        (*prev).next.set(node);
        (*head).previous.set(node);
    }
}

fn alloc_queue(
    parent: *mut Queue,
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
) -> *mut Queue {
    let q = Box::into_raw(Box::new(Queue {
        parent: Cell::new(parent),
        headtail: Node::new_unlinked(),
        on_put: Cell::new(on_put),
        data: Cell::new(data),
        size: Cell::new(0),
    }));
    // SAFETY: `q` was just allocated by `Box::into_raw` and is uniquely owned here.
    unsafe {
        (*q).headtail.init_self();
    }
    q
}

pub fn reovim_multiqueue_new(
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
) -> *mut Queue {
    alloc_queue(ptr::null_mut(), on_put, data)
}

fn child(parent: LiveQueue<'_>) -> *mut Queue {
    let q = parent.get();
    assert!(q.parent.get().is_null());
    q.size.set(q.size.get().wrapping_add(1));
    alloc_queue(parent.as_ptr(), None, ptr::null_mut())
}

/// # Safety
/// `q` must point to a live, externally synchronized `Queue` with exclusive
/// teardown ownership (no child queue or other alias may access `q` afterwards).
pub unsafe fn reovim_multiqueue_free(q: *mut Queue) {
    assert!(!q.is_null(), "multiqueue pointer must not be null");
    // SAFETY: `q` is a live `Queue` exclusively owned for teardown; the `LiveQueue`
    // borrow ends before `Box::from_raw(q)` reclaims the allocation.
    unsafe {
        {
            let lq = LiveQueue::from_raw(q);
            let head = ptr::from_ref(&lq.get().headtail).cast_mut();
            let mut node = lq.get().headtail.next.get();
            while node != head {
                let next = (*node).next.get();
                let item = node_data(node);
                if !lq.is_root() {
                    let parent = (*item).data.get().item.parent_item;
                    unlink(ptr::addr_of_mut!((*parent).node));
                    free_item(Box::from_raw(parent));
                }
                unlink(node);
                free_item(Box::from_raw(item));
                node = next;
            }
        }
        drop(Box::from_raw(q));
    }
}

fn get(q: LiveQueue<'_>) -> Event {
    if q.is_empty() {
        return NIL;
    }
    let q = q.as_ptr();
    // SAFETY: `q` is a live non-empty `Queue` with a well-formed intrusive list.
    unsafe {
        let node = (*q).headtail.next.get();
        unlink(node);
        let item = node_data(node);
        assert!(!(*item).link.get() || (*q).parent.get().is_null());
        let event = if (*item).link.get() {
            let linked = LiveQueue::from_raw((*item).data.get().queue);
            assert!(!linked.is_empty());
            let child = node_data((*linked.as_ptr()).headtail.next.get());
            let ev = (*child).data.get().item.event;
            unlink(ptr::addr_of_mut!((*child).node));
            free_item(Box::from_raw(child));
            ev
        } else {
            let data = (*item).data.get().item;
            if !data.parent_item.is_null() {
                unlink(ptr::addr_of_mut!((*data.parent_item).node));
                free_item(Box::from_raw(data.parent_item));
                (*item).data.set(Data {
                    item: ItemData {
                        event: data.event,
                        parent_item: ptr::null_mut(),
                    },
                });
            }
            data.event
        };
        (*q).size.set((*q).size.get().wrapping_sub(1));
        free_item(Box::from_raw(item));
        event
    }
}

/// # Safety
/// Any registered parent `on_put` callback and its `data` pointer must satisfy
/// their Native lifetime contract.
unsafe fn put(q: LiveQueue<'_>, event: Event) {
    let q = q.as_ptr();
    // SAFETY: `q` is a live `Queue` and any parent `on_put` callback is valid.
    unsafe {
        let item = Box::into_raw(alloc_item(
            Data {
                item: ItemData {
                    event,
                    parent_item: ptr::null_mut(),
                },
            },
            false,
        ));
        append(
            ptr::addr_of_mut!((*q).headtail),
            ptr::addr_of_mut!((*item).node),
        );
        let parent = (*q).parent.get();
        if !parent.is_null() {
            let link = Box::into_raw(alloc_item(Data { queue: q }, true));
            (*item).data.set(Data {
                item: ItemData {
                    event,
                    parent_item: link,
                },
            });
            append(
                ptr::addr_of_mut!((*parent).headtail),
                ptr::addr_of_mut!((*link).node),
            );
        }
        (*q).size.set((*q).size.get().wrapping_add(1));
        if !parent.is_null()
            && let Some(callback) = (*parent).on_put.get()
        {
            callback(parent, (*parent).data.get());
        }
    }
}

/// # Safety
/// Any registered destination parent `on_put` callback and its `data` pointer
/// must satisfy their Native lifetime contract.
unsafe fn move_events(destination: LiveQueue<'_>, source: LiveQueue<'_>) {
    if source.is_empty() {
        return;
    }
    let dst = destination.as_ptr();
    let src = source.as_ptr();
    // SAFETY: `destination` and `source` are live `Queue`s; any parent `on_put` is valid.
    unsafe {
        // Root-only nodes need neither parent notification nor a new allocation.
        // Roots containing child links retain the original path.
        if source != destination && (*src).parent.get().is_null() && (*dst).parent.get().is_null() {
            let head = ptr::addr_of_mut!((*src).headtail);
            let mut node = (*head).next.get();
            let mut count = 0usize;
            while node != head && !(*node_data(node)).link.get() {
                count += 1;
                node = (*node).next.get();
            }
            if node == head {
                if count != 0 {
                    let target = ptr::addr_of_mut!((*dst).headtail);
                    let first = (*head).next.get();
                    let last = (*head).previous.get();
                    let target_prev = (*target).previous.get();
                    (*target_prev).next.set(first);
                    (*first).previous.set(target_prev);
                    (*last).next.set(target);
                    (*target).previous.set(last);
                    (*head).init_self();
                    (*src).size.set((*src).size.get().wrapping_sub(count));
                    (*dst).size.set((*dst).size.get().wrapping_add(count));
                }
                return;
            }
        }
        move_linked_events(destination, source);
    }
}

// Keep the established root splice path separate from callback-capable moves.
#[inline(never)]
unsafe fn move_linked_events(destination: LiveQueue<'_>, source: LiveQueue<'_>) {
    let dst = destination.as_ptr();
    let src = source.as_ptr();
    // SAFETY: `destination` and `source` are live `Queue`s; any parent `on_put` is valid.
    unsafe {
        while !source.is_empty() {
            let source_node = (*src).headtail.next.get();
            let source_item = node_data(source_node);
            let (item, node, mut link) = if (*source_item).link.get() {
                // Root extraction consumes the child's head without changing its
                // registered size, exactly as `get`. Reuse both nodes.
                let child = LiveQueue::from_raw((*source_item).data.get().queue);
                assert!(!child.is_empty());
                let node = (*child.as_ptr()).headtail.next.get();
                let item = node_data(node);
                unlink(source_node);
                unlink(node);
                (item, node, source_item)
            } else {
                let link = (*source_item).data.get().item.parent_item;
                unlink(source_node);
                if !link.is_null() {
                    unlink(ptr::addr_of_mut!((*link).node));
                }
                (source_item, source_node, link)
            };
            (*src).size.set((*src).size.get().wrapping_sub(1));
            let parent = (*dst).parent.get();
            if parent.is_null() {
                if !link.is_null() {
                    free_item(Box::from_raw(link));
                    link = ptr::null_mut();
                }
            } else {
                if link.is_null() {
                    link = Box::into_raw(alloc_item(Data { queue: dst }, true));
                } else {
                    (*link).data.set(Data { queue: dst });
                }
                append(
                    ptr::addr_of_mut!((*parent).headtail),
                    ptr::addr_of_mut!((*link).node),
                );
            }
            let event = (*item).data.get().item.event;
            (*item).data.set(Data {
                item: ItemData {
                    event,
                    parent_item: link,
                },
            });
            append(ptr::addr_of_mut!((*dst).headtail), node);
            (*dst).size.set((*dst).size.get().wrapping_add(1));
            if !parent.is_null()
                && let Some(callback) = (*parent).on_put.get()
            {
                callback(parent, (*parent).data.get());
            }
            // The callback may consume these nodes or change queue parents.
            // No node/link or mutable queue-state snapshot is used afterwards.
        }
    }
}

/// # Safety
/// Every queued event handler and its `argv` must satisfy its Native lifetime contract.
unsafe fn process(q: LiveQueue<'_>) {
    if q.is_empty() {
        return;
    }
    let _script = reovim_base::own_work::Script::runs();
    while !q.is_empty() {
        let mut event = get(q);
        if let Some(callback) = event.handler {
            // SAFETY: Caller upholds the event callback and `argv` lifetime contract.
            unsafe { callback(event.argv.as_mut_ptr()) };
        }
    }
}

fn purge(q: LiveQueue<'_>) {
    while !q.is_empty() {
        let _ = get(q);
    }
}

unsafe extern "C" fn oneshot(argv: *mut *mut c_void) {
    // SAFETY: `argv[0]` points to a `Multicast` allocated by `create_oneshot` whose refcount
    // tracks remaining queued invocations.
    unsafe {
        let data = (*argv).cast::<Multicast>();
        if !(*data).fired {
            (*data).fired = true;
            if let Some(callback) = (*data).event.handler {
                callback(ptr::addr_of_mut!((*data).event.argv).cast());
            }
        }
        (*data).refcount = (*data).refcount.wrapping_sub(1);
        if (*data).refcount == 0 {
            drop(Box::from_raw(data));
        }
    }
}

pub fn reovim_event_create_oneshot(event: Event, count: i32) -> Event {
    let data = Box::into_raw(Box::new(Multicast {
        event,
        fired: false,
        refcount: count,
    }));
    let mut result = NIL;
    result.handler = Some(oneshot);
    result.argv[0] = data.cast();
    result
}

macro_rules! export {
    ($name:ident, ($q:ident: *mut Queue $(, $arg:ident: $ty:ty)*) -> $ret:ty, |$lq:ident| $body:expr) => {
        /// # Safety
        /// Queue/list storage is valid and externally synchronized.
        /// Callbacks obey Native lifetime contracts.
        pub unsafe fn $name($q: *mut Queue $(, $arg: $ty)*) -> $ret {
            // SAFETY: Caller upholds the multiqueue pointer/synchronization contract.
            unsafe {
                let $lq = LiveQueue::from_raw($q);
                $body
            }
        }
    };
}
export!(reovim_multiqueue_new_child, (parent: *mut Queue) -> *mut Queue, |q| child(q));
export!(reovim_multiqueue_get, (q: *mut Queue) -> Event, |q| get(q));
export!(reovim_multiqueue_put_event, (q: *mut Queue, event: Event) -> (), |q| put(q, event));
export!(
    reovim_multiqueue_move_events,
    (destination: *mut Queue, source: *mut Queue) -> (),
    |dst| move_events(dst, LiveQueue::from_raw(source))
);
export!(reovim_multiqueue_process_events, (q: *mut Queue) -> (), |q| process(q));
export!(reovim_multiqueue_purge_events, (q: *mut Queue) -> (), |q| purge(q));
export!(reovim_multiqueue_empty, (q: *mut Queue) -> bool, |q| q.is_empty());
export!(reovim_multiqueue_size, (q: *mut Queue) -> usize, |q| q.len());

macro_rules! c_entry {
    (safe $c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        #[unsafe(export_name = $c_name)]
        pub extern "C" fn $entry($($arg: $ty),*) -> $ret {
            $kernel($($arg,)*)
        }
    };
    ($c_name:literal, $entry:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty, $body:expr) => {
        /// # Safety
        /// Retains Neovim's `event/multiqueue.c` C entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds Neovim's `event/multiqueue.c` C entry contract.
            unsafe { $body }
        }
    };
}

c_entry!(safe "multiqueue_new", entry_multiqueue_new, reovim_multiqueue_new, (on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>, data: *mut c_void) -> *mut Queue);
c_entry!("multiqueue_new_child", entry_multiqueue_new_child, (parent: *mut Queue) -> *mut Queue, reovim_multiqueue_new_child(parent));
c_entry!("multiqueue_free", entry_multiqueue_free, (q: *mut Queue) -> (), reovim_multiqueue_free(q));
c_entry!("multiqueue_get", entry_multiqueue_get, (q: *mut Queue) -> Event, reovim_multiqueue_get(q));
c_entry!("multiqueue_put_event", entry_multiqueue_put_event, (q: *mut Queue, event: Event) -> (), reovim_multiqueue_put_event(q, event));
c_entry!("multiqueue_move_events", entry_multiqueue_move_events, (destination: *mut Queue, source: *mut Queue) -> (), reovim_multiqueue_move_events(destination, source));
c_entry!("multiqueue_process_events", entry_multiqueue_process_events, (q: *mut Queue) -> (), reovim_multiqueue_process_events(q));
c_entry!("multiqueue_purge_events", entry_multiqueue_purge_events, (q: *mut Queue) -> (), reovim_multiqueue_purge_events(q));
c_entry!("multiqueue_empty", entry_multiqueue_empty, (q: *mut Queue) -> bool, reovim_multiqueue_empty(q));
c_entry!(
    "multiqueue_replace_parent",
    entry_multiqueue_replace_parent,
    (q: *mut Queue, parent: *mut Queue) -> (),
    LiveQueue::from_raw(q).replace_parent(if parent.is_null() {
        None
    } else {
        Some(LiveQueue::from_raw(parent))
    })
);
c_entry!("multiqueue_size", entry_multiqueue_size, (q: *mut Queue) -> usize, reovim_multiqueue_size(q));
c_entry!(safe "event_create_oneshot", entry_event_create_oneshot, reovim_event_create_oneshot, (event: Event, count: i32) -> Event);
reovim_base::layout!(
    reovim_event_multiqueue_layout,
    Event { handler, argv },
    Node { next, previous },
    Queue {
        parent,
        headtail,
        on_put,
        data,
        size
    },
    Item { data, link, node },
    Multicast {
        event,
        fired,
        refcount
    }
);

#[doc(hidden)]
pub fn item_freelist_len() -> usize {
    ITEM_FREELIST.with(|fl| fl.len.get())
}

#[doc(hidden)]
pub const ITEM_FREELIST_CAP_FOR_TEST: usize = ITEM_FREELIST_CAP;
