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
    if let Ok(Some(mut item)) = ITEM_FREELIST.try_with(ItemFreelist::pop) {
        item.data = data;
        item.link = link;
        return item;
    }
    Box::new(Item {
        data,
        link,
        node: Node {
            next: ptr::null_mut(),
            previous: ptr::null_mut(),
        },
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
    pub next: *mut Node,
    previous: *mut Node,
}
#[repr(C)]
pub struct Queue {
    parent: *mut Queue,
    headtail: Node,
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
    size: usize,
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
#[repr(C)]
pub struct Item {
    data: Data,
    link: bool,
    node: Node,
}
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
/// Holds `NonNull<Queue>` rather than `&mut Queue` because `Queue::headtail`
/// is an intrusive self-referential sentinel and re-entrant `on_put` / event
/// callbacks may access the same queue while an operation is on the stack.
mod sealed {
    use core::ptr::NonNull;

    #[derive(Clone, Copy, PartialEq, Eq)]
    pub(super) struct LiveQueue(NonNull<super::Queue>);

    impl LiveQueue {
        /// # Safety
        /// `q` must point to a live, externally synchronized `Queue` with
        /// well-formed intrusive list and parent/child links.
        #[inline]
        pub(super) unsafe fn from_raw(q: *mut super::Queue) -> Self {
            Self(NonNull::new(q).expect("multiqueue pointer must not be null"))
        }

        #[inline]
        pub(super) fn as_ptr(self) -> *mut super::Queue {
            self.0.as_ptr()
        }
    }
}
use sealed::LiveQueue;

impl LiveQueue {
    #[inline]
    fn is_empty(self) -> bool {
        // SAFETY: `self` points to a live `Queue` with an initialized `headtail` sentinel.
        unsafe {
            let head = ptr::addr_of!((*self.as_ptr()).headtail);
            (*head).next.cast_const() == head
        }
    }

    #[inline]
    fn len(self) -> usize {
        // SAFETY: `self` points to a live `Queue`.
        unsafe { (*self.as_ptr()).size }
    }

    #[inline]
    fn replace_parent(self, parent: Option<LiveQueue>) {
        assert!(self.is_empty());
        // SAFETY: `self` is a live empty `Queue`; `parent` is null or a live `Queue`.
        unsafe {
            (*self.as_ptr()).parent = parent.map_or(ptr::null_mut(), LiveQueue::as_ptr);
        }
    }
}

#[inline]
fn node_data(node: *mut Node) -> *mut Item {
    node.wrapping_byte_sub(mem::offset_of!(Item, node)).cast()
}

unsafe fn unlink(node: *mut Node) {
    // SAFETY: `node` is linked into a well-formed circular doubly-linked list.
    unsafe {
        (*(*node).previous).next = (*node).next;
        (*(*node).next).previous = (*node).previous;
    }
}

unsafe fn append(head: *mut Node, node: *mut Node) {
    // SAFETY: `head` is a live circular list sentinel and `node` is a writable unlinked node.
    unsafe {
        (*node).next = head;
        (*node).previous = (*head).previous;
        (*(*head).previous).next = node;
        (*head).previous = node;
    }
}

fn alloc_queue(
    parent: *mut Queue,
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
) -> *mut Queue {
    let q = Box::into_raw(Box::new(Queue {
        parent,
        headtail: Node {
            next: ptr::null_mut(),
            previous: ptr::null_mut(),
        },
        on_put,
        data,
        size: 0,
    }));
    // SAFETY: `q` was just allocated by `Box::into_raw` and is uniquely owned here.
    unsafe {
        let head = ptr::addr_of_mut!((*q).headtail);
        (*head).next = head;
        (*head).previous = head;
    }
    q
}

pub fn reovim_multiqueue_new(
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
) -> *mut Queue {
    alloc_queue(ptr::null_mut(), on_put, data)
}

fn child(parent: LiveQueue) -> *mut Queue {
    let parent_ptr = parent.as_ptr();
    // SAFETY: `parent` is a live root `Queue`.
    unsafe {
        assert!((*parent_ptr).parent.is_null());
        (*parent_ptr).size = (*parent_ptr).size.wrapping_add(1);
    }
    alloc_queue(parent_ptr, None, ptr::null_mut())
}

/// # Safety
/// Caller holds exclusive teardown ownership of `q` (no child queue or other
/// alias may access `q` afterwards).
unsafe fn free(q: LiveQueue) {
    let q = q.as_ptr();
    // SAFETY: `q` is a live `Queue` exclusively owned for teardown.
    unsafe {
        let head = ptr::addr_of_mut!((*q).headtail);
        let mut node = (*head).next;
        while node != head {
            let next = (*node).next;
            let item = node_data(node);
            if !(*q).parent.is_null() {
                let parent = (*item).data.item.parent_item;
                unlink(ptr::addr_of_mut!((*parent).node));
                free_item(Box::from_raw(parent));
            }
            unlink(node);
            free_item(Box::from_raw(item));
            node = next;
        }
        drop(Box::from_raw(q));
    }
}

fn get(q: LiveQueue) -> Event {
    if q.is_empty() {
        return NIL;
    }
    let q = q.as_ptr();
    // SAFETY: `q` is a live non-empty `Queue` with a well-formed intrusive list.
    unsafe {
        let node = (*q).headtail.next;
        unlink(node);
        let item = node_data(node);
        assert!(!(*item).link || (*q).parent.is_null());
        let event = if (*item).link {
            let linked = LiveQueue::from_raw((*item).data.queue);
            assert!(!linked.is_empty());
            let child = node_data((*linked.as_ptr()).headtail.next);
            let ev = (*child).data.item.event;
            unlink(ptr::addr_of_mut!((*child).node));
            free_item(Box::from_raw(child));
            ev
        } else {
            let parent = (*item).data.item.parent_item;
            if !parent.is_null() {
                unlink(ptr::addr_of_mut!((*parent).node));
                free_item(Box::from_raw(parent));
                (*item).data.item.parent_item = ptr::null_mut();
            }
            (*item).data.item.event
        };
        (*q).size = (*q).size.wrapping_sub(1);
        free_item(Box::from_raw(item));
        event
    }
}

/// # Safety
/// Any registered parent `on_put` callback and its `data` pointer must satisfy
/// their Native lifetime contract.
unsafe fn put(q: LiveQueue, event: Event) {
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
        let parent = (*q).parent;
        if !parent.is_null() {
            let link = Box::into_raw(alloc_item(Data { queue: q }, true));
            ptr::addr_of_mut!((*item).data.item.parent_item).write(link);
            append(
                ptr::addr_of_mut!((*parent).headtail),
                ptr::addr_of_mut!((*link).node),
            );
        }
        (*q).size = (*q).size.wrapping_add(1);
        if !parent.is_null()
            && let Some(callback) = (*parent).on_put
        {
            callback(parent, (*parent).data);
        }
    }
}

/// # Safety
/// Any registered destination parent `on_put` callback and its `data` pointer
/// must satisfy their Native lifetime contract.
unsafe fn move_events(destination: LiveQueue, source: LiveQueue) {
    if source.is_empty() {
        return;
    }
    let dst = destination.as_ptr();
    let src = source.as_ptr();
    // SAFETY: `destination` and `source` are live `Queue`s; any parent `on_put` is valid.
    unsafe {
        // Root-only nodes need neither parent notification nor a new allocation.
        // Roots containing child links retain the original path.
        if source != destination && (*src).parent.is_null() && (*dst).parent.is_null() {
            let head = ptr::addr_of_mut!((*src).headtail);
            let mut node = (*head).next;
            let mut count = 0usize;
            while node != head && !(*node_data(node)).link {
                count += 1;
                node = (*node).next;
            }
            if node == head {
                if count != 0 {
                    let target = ptr::addr_of_mut!((*dst).headtail);
                    let first = (*head).next;
                    let last = (*head).previous;
                    (*(*target).previous).next = first;
                    (*first).previous = (*target).previous;
                    (*last).next = target;
                    (*target).previous = last;
                    (*head).next = head;
                    (*head).previous = head;
                    (*src).size = (*src).size.wrapping_sub(count);
                    (*dst).size = (*dst).size.wrapping_add(count);
                }
                return;
            }
        }
        move_linked_events(destination, source);
    }
}

// Keep the established root splice path separate from callback-capable moves.
#[inline(never)]
unsafe fn move_linked_events(destination: LiveQueue, source: LiveQueue) {
    let dst = destination.as_ptr();
    let src = source.as_ptr();
    // SAFETY: `destination` and `source` are live `Queue`s; any parent `on_put` is valid.
    unsafe {
        while !source.is_empty() {
            let source_node = (*src).headtail.next;
            let source_item = node_data(source_node);
            let (item, node, mut link) = if (*source_item).link {
                // Root extraction consumes the child's head without changing its
                // registered size, exactly as `get`. Reuse both nodes.
                let child = LiveQueue::from_raw((*source_item).data.queue);
                assert!(!child.is_empty());
                let node = (*child.as_ptr()).headtail.next;
                let item = node_data(node);
                unlink(source_node);
                unlink(node);
                (item, node, source_item)
            } else {
                let link = (*source_item).data.item.parent_item;
                unlink(source_node);
                if !link.is_null() {
                    unlink(ptr::addr_of_mut!((*link).node));
                }
                (source_item, source_node, link)
            };
            (*src).size = (*src).size.wrapping_sub(1);
            let parent = (*dst).parent;
            if parent.is_null() {
                if !link.is_null() {
                    free_item(Box::from_raw(link));
                    link = ptr::null_mut();
                }
            } else {
                if link.is_null() {
                    link = Box::into_raw(alloc_item(Data { queue: dst }, true));
                } else {
                    ptr::addr_of_mut!((*link).data).write(Data { queue: dst });
                }
                append(
                    ptr::addr_of_mut!((*parent).headtail),
                    ptr::addr_of_mut!((*link).node),
                );
            }
            ptr::addr_of_mut!((*item).data.item.parent_item).write(link);
            append(ptr::addr_of_mut!((*dst).headtail), node);
            (*dst).size = (*dst).size.wrapping_add(1);
            if !parent.is_null()
                && let Some(callback) = (*parent).on_put
            {
                callback(parent, (*parent).data);
            }
            // The callback may consume these nodes or change queue parents.
            // No node/link or mutable queue-state snapshot is used afterwards.
        }
    }
}

/// # Safety
/// Every queued event handler and its `argv` must satisfy its Native lifetime contract.
unsafe fn process(q: LiveQueue) {
    while !q.is_empty() {
        let mut event = get(q);
        if let Some(callback) = event.handler {
            // SAFETY: Caller upholds the event callback and `argv` lifetime contract.
            unsafe { callback(event.argv.as_mut_ptr()) };
        }
    }
}

fn purge(q: LiveQueue) {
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
export!(reovim_multiqueue_free, (q: *mut Queue) -> (), |q| free(q));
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
