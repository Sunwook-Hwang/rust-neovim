//! Intrusive parent/child event queues, synchronized by the caller.
//! Counters retain the Native convention (including child registration).
use core::{cell::Cell, ffi::c_void, mem, ptr};
use reovim_base::allocation::{reovim_xfree, reovim_xmalloc};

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
impl Queue {
    #[inline]
    fn is_empty(&self) -> bool {
        self.headtail.next.cast_const() == &raw const self.headtail
    }

    #[inline]
    fn len(&self) -> usize {
        self.size
    }

    #[inline]
    fn set_parent(&mut self, parent: *mut Queue) {
        assert!(self.is_empty());
        self.parent = parent;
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

unsafe fn init_queue(
    q: *mut Queue,
    parent: *mut Queue,
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
) {
    // SAFETY: `q` points to freshly allocated writable `Queue` storage.
    unsafe {
        ptr::addr_of_mut!((*q).parent).write(parent);
        ptr::addr_of_mut!((*q).on_put).write(on_put);
        ptr::addr_of_mut!((*q).data).write(data);
        ptr::addr_of_mut!((*q).size).write(0);
        let head = ptr::addr_of_mut!((*q).headtail);
        head.write(Node {
            next: head,
            previous: head,
        });
    }
}

unsafe fn new(
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
) -> *mut Queue {
    // SAFETY: `h` is a valid allocation host; initializes a new root `Queue`.
    unsafe {
        let q = reovim_xmalloc(mem::size_of::<Queue>()).cast::<Queue>();
        init_queue(q, ptr::null_mut(), on_put, data);
        q
    }
}

unsafe fn child(parent: *mut Queue) -> *mut Queue {
    // SAFETY: `parent` is a live root `Queue` and `h` is a valid allocation host.
    unsafe {
        assert!((*parent).parent.is_null());
        (*parent).size = (*parent).size.wrapping_add(1);
        let q = reovim_xmalloc(mem::size_of::<Queue>()).cast::<Queue>();
        init_queue(q, parent, None, ptr::null_mut());
        q
    }
}

unsafe fn free(q: *mut Queue) {
    assert!(!q.is_null());
    // SAFETY: `q` is a live `Queue` exclusively owned for teardown under `h`.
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
        reovim_xfree(q.cast());
    }
}

unsafe fn empty(q: *mut Queue) -> bool {
    assert!(!q.is_null());
    // SAFETY: Caller supplies a live `Queue`.
    unsafe { (&*q).is_empty() }
}

unsafe fn get(q: *mut Queue) -> Event {
    assert!(!q.is_null());
    // SAFETY: Caller supplies a live `Queue` and valid `AllocationHost`.
    unsafe {
        if (&*q).is_empty() {
            return NIL;
        }
        let node = (*q).headtail.next;
        unlink(node);
        let item = node_data(node);
        assert!(!(*item).link || (*q).parent.is_null());
        let event = if (*item).link {
            let linked = (*item).data.queue;
            assert!(!(&*linked).is_empty());
            let child = node_data((*linked).headtail.next);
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

unsafe fn put(q: *mut Queue, event: Event) {
    assert!(!q.is_null());
    // SAFETY: Caller supplies a live `Queue`.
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

unsafe fn move_events(destination: *mut Queue, source: *mut Queue) {
    // SAFETY: Caller supplies live `destination`/`source` queues and valid `AllocationHost`.
    unsafe {
        if (&*source).is_empty() {
            return;
        }
        // Root-only nodes need neither parent notification nor a new allocation.
        // Roots containing child links retain the original path.
        if source != destination && (*source).parent.is_null() && (*destination).parent.is_null() {
            let head = ptr::addr_of_mut!((*source).headtail);
            let mut node = (*head).next;
            let mut count = 0usize;
            while node != head && !(*node_data(node)).link {
                count += 1;
                node = (*node).next;
            }
            if node == head {
                if count != 0 {
                    let target = ptr::addr_of_mut!((*destination).headtail);
                    let first = (*head).next;
                    let last = (*head).previous;
                    (*(*target).previous).next = first;
                    (*first).previous = (*target).previous;
                    (*last).next = target;
                    (*target).previous = last;
                    (*head).next = head;
                    (*head).previous = head;
                    (*source).size = (*source).size.wrapping_sub(count);
                    (*destination).size = (*destination).size.wrapping_add(count);
                }
                return;
            }
        }
        move_linked_events(destination, source);
    }
}

// Keep the established root splice path separate from callback-capable moves.
#[inline(never)]
unsafe fn move_linked_events(destination: *mut Queue, source: *mut Queue) {
    // SAFETY: Caller supplies live `destination`/`source` queues and valid `AllocationHost`.
    unsafe {
        while !(&*source).is_empty() {
            let source_node = (*source).headtail.next;
            let source_item = node_data(source_node);
            let (item, node, mut link) = if (*source_item).link {
                // Root extraction consumes the child's head without changing its
                // registered size, exactly as `get`. Reuse both nodes.
                let child = (*source_item).data.queue;
                assert!(!(&*child).is_empty());
                let node = (*child).headtail.next;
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
            (*source).size = (*source).size.wrapping_sub(1);
            let parent = (*destination).parent;
            if parent.is_null() {
                if !link.is_null() {
                    free_item(Box::from_raw(link));
                    link = ptr::null_mut();
                }
            } else {
                if link.is_null() {
                    link = Box::into_raw(alloc_item(Data { queue: destination }, true));
                } else {
                    ptr::addr_of_mut!((*link).data).write(Data { queue: destination });
                }
                append(
                    ptr::addr_of_mut!((*parent).headtail),
                    ptr::addr_of_mut!((*link).node),
                );
            }
            ptr::addr_of_mut!((*item).data.item.parent_item).write(link);
            append(ptr::addr_of_mut!((*destination).headtail), node);
            (*destination).size = (*destination).size.wrapping_add(1);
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

unsafe fn process(q: *mut Queue) {
    assert!(!q.is_null());
    // SAFETY: Caller supplies a live `Queue` and valid `AllocationHost`.
    unsafe {
        while !(&*q).is_empty() {
            let mut event = get(q);
            if let Some(callback) = event.handler {
                callback(event.argv.as_mut_ptr());
            }
        }
    }
}

unsafe fn purge(q: *mut Queue) {
    assert!(!q.is_null());
    // SAFETY: Caller supplies a live `Queue` and valid `AllocationHost`.
    unsafe {
        while !(&*q).is_empty() {
            let _ = get(q);
        }
    }
}

unsafe fn replace_parent(q: *mut Queue, parent: *mut Queue) {
    // SAFETY: Caller supplies a live `Queue`.
    let q = unsafe { &mut *q };
    q.set_parent(parent);
}

unsafe fn size(q: *mut Queue) -> usize {
    // SAFETY: Caller supplies a live `Queue`.
    unsafe { (&*q).len() }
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
            reovim_xfree(data.cast());
        }
    }
}

unsafe fn create_oneshot(event: Event, count: i32) -> Event {
    // SAFETY: `h` is a valid allocation host that outlives all `count` queued invocations.
    let data = unsafe {
        let data = reovim_xmalloc(mem::size_of::<Multicast>()).cast::<Multicast>();
        data.write(Multicast {
            event,
            fired: false,
            refcount: count,
        });
        data
    };
    let mut result = NIL;
    result.handler = Some(oneshot);
    result.argv[0] = data.cast();
    result
}

macro_rules! export {
    ($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
        /// # Safety
        /// Queue/list storage and the allocation host are valid and externally synchronized.
        /// Callbacks obey Native lifetime contracts; the host outlives queued one-shot events.
        pub unsafe fn $name($($arg:$ty),*)->$ret {
            // SAFETY: Caller upholds the multiqueue pointer/synchronization contract.
            unsafe {$kernel($($arg),*)}
        }
    }
}
export!(reovim_multiqueue_new,new,(on_put:Option<unsafe extern "C" fn(*mut Queue,*mut c_void)>,data:*mut c_void)->*mut Queue);
export!(reovim_multiqueue_new_child,child,(parent:*mut Queue)->*mut Queue);
export!(reovim_multiqueue_free,free,(q:*mut Queue)->());
export!(reovim_multiqueue_get,get,(q:*mut Queue)->Event);
export!(reovim_multiqueue_put_event,put,(q:*mut Queue,event:Event)->());
export!(reovim_multiqueue_move_events,move_events,(destination:*mut Queue,source:*mut Queue)->());
export!(reovim_multiqueue_process_events,process,(q:*mut Queue)->());
export!(reovim_multiqueue_purge_events,purge,(q:*mut Queue)->());
export!(reovim_multiqueue_empty,empty,(q:*mut Queue)->bool);
export!(reovim_multiqueue_size,size,(q:*mut Queue)->usize);
export!(reovim_event_create_oneshot,create_oneshot,(event:Event,count:i32)->Event);

macro_rules! c_entry {
    ($c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's `event/multiqueue.c` C entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds Neovim's `event/multiqueue.c` C entry contract.
            unsafe { $kernel($($arg,)* ) }
        }
    };
}

c_entry!("multiqueue_new", entry_multiqueue_new, new, (on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>, data: *mut c_void) -> *mut Queue);
c_entry!("multiqueue_new_child", entry_multiqueue_new_child, child, (parent: *mut Queue) -> *mut Queue);
c_entry!("multiqueue_free", entry_multiqueue_free, free, (q: *mut Queue) -> ());
c_entry!("multiqueue_get", entry_multiqueue_get, get, (q: *mut Queue) -> Event);
c_entry!("multiqueue_put_event", entry_multiqueue_put_event, put, (q: *mut Queue, event: Event) -> ());
c_entry!("multiqueue_move_events", entry_multiqueue_move_events, move_events, (destination: *mut Queue, source: *mut Queue) -> ());
c_entry!("multiqueue_process_events", entry_multiqueue_process_events, process, (q: *mut Queue) -> ());
c_entry!("multiqueue_purge_events", entry_multiqueue_purge_events, purge, (q: *mut Queue) -> ());
c_entry!("multiqueue_empty", entry_multiqueue_empty, empty, (q: *mut Queue) -> bool);
c_entry!("multiqueue_replace_parent", entry_multiqueue_replace_parent, replace_parent, (q: *mut Queue, parent: *mut Queue) -> ());
c_entry!("multiqueue_size", entry_multiqueue_size, size, (q: *mut Queue) -> usize);
c_entry!("event_create_oneshot", entry_event_create_oneshot, create_oneshot, (event: Event, count: i32) -> Event);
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
