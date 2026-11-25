//! Intrusive parent/child event queues, synchronized by the caller.
//! Counters retain the Native convention (including child registration).
use crate::allocation::{AllocationHost, reovim_xfree, reovim_xmalloc};
use core::{cell::RefCell, ffi::c_void, mem, ptr};

const ITEM_FREELIST_CAP: usize = 64;

struct ItemFreelist {
    items: RefCell<Vec<*mut Item>>,
}

impl ItemFreelist {
    const fn new() -> Self {
        Self {
            items: RefCell::new(Vec::new()),
        }
    }

    #[inline]
    fn pop(&self) -> Option<*mut Item> {
        self.items.try_borrow_mut().ok()?.pop()
    }

    #[inline]
    fn push(&self, item: *mut Item) -> bool {
        let Ok(mut items) = self.items.try_borrow_mut() else {
            return false;
        };
        if items.len() >= ITEM_FREELIST_CAP {
            return false;
        }
        items.push(item);
        true
    }

    fn drain_with(&self, h: *const AllocationHost) {
        let Ok(mut items) = self.items.try_borrow_mut() else {
            return;
        };
        for item in items.drain(..) {
            // SAFETY: Every pointer cached in `items` was originally allocated with
            // `reovim_xmalloc(size_of::<Item>(), ...)` and unlinked from all queues before
            // being pushed here; `drain(..)` ensures each pointer is freed at most once,
            // and `h` is a valid allocation host provided by teardown or `Drop`.
            unsafe { reovim_xfree(item.cast(), h) };
        }
    }
}

impl Drop for ItemFreelist {
    fn drop(&mut self) {
        self.drain_with(&raw const reovim_allocation_host);
    }
}

std::thread_local! {
    static ITEM_FREELIST: ItemFreelist = const { ItemFreelist::new() };
}

#[inline]
unsafe fn alloc_item(h: *const AllocationHost) -> *mut Item {
    if let Ok(Some(item)) = ITEM_FREELIST.try_with(ItemFreelist::pop) {
        return item;
    }
    // SAFETY: Caller passes a valid `AllocationHost` pointer; `reovim_xmalloc` returns
    // an aligned allocation of `size_of::<Item>()` bytes (or aborts on OOM).
    unsafe { reovim_xmalloc(mem::size_of::<Item>(), h).cast::<Item>() }
}

#[inline]
unsafe fn free_item(item: *mut Item, h: *const AllocationHost) {
    if let Ok(true) = ITEM_FREELIST.try_with(|fl| fl.push(item)) {
        return;
    }
    // SAFETY: `item` was allocated via `alloc_item` (`reovim_xmalloc`), has already been
    // unlinked from all queues, and is not cached on the freelist; `h` is a valid host.
    unsafe { reovim_xfree(item.cast(), h) }
}

/// Release all cached `Item` nodes on the current thread's freelist.
/// Called during `reovim_event_teardown` (and automatically on thread exit via `Drop`).
pub(crate) fn drain_item_freelist(h: *const AllocationHost) {
    let _ = ITEM_FREELIST.try_with(|fl| fl.drain_with(h));
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Event {
    pub handler: Option<unsafe extern "C" fn(*mut *mut c_void)>,
    pub argv: [*mut c_void; 10],
}
#[repr(C)]
pub struct Node {
    next: *mut Node,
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
    allocation: *const AllocationHost,
}
const NIL: Event = Event {
    handler: None,
    argv: [ptr::null_mut(); 10],
};
unsafe fn unlink(node: *mut Node) {
    unsafe {
        (*(*node).previous).next = (*node).next;
        (*(*node).next).previous = (*node).previous;
    }
}
unsafe fn append(head: *mut Node, node: *mut Node) {
    unsafe {
        (*node).next = head;
        (*node).previous = (*head).previous;
        (*(*head).previous).next = node;
        (*head).previous = node;
    }
}
unsafe fn node_data(node: *mut Node, _: *const AllocationHost) -> *mut Item {
    unsafe { node.byte_sub(mem::offset_of!(Item, node)).cast() }
}
unsafe fn create(
    parent: *mut Queue,
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
    h: *const AllocationHost,
) -> *mut Queue {
    unsafe {
        let q = reovim_xmalloc(mem::size_of::<Queue>(), h).cast::<Queue>();
        ptr::addr_of_mut!((*q).parent).write(parent);
        ptr::addr_of_mut!((*q).on_put).write(on_put);
        ptr::addr_of_mut!((*q).data).write(data);
        ptr::addr_of_mut!((*q).size).write(0);
        let head = ptr::addr_of_mut!((*q).headtail);
        head.write(Node {
            next: head,
            previous: head,
        });
        q
    }
}
unsafe fn new(
    on_put: Option<unsafe extern "C" fn(*mut Queue, *mut c_void)>,
    data: *mut c_void,
    h: *const AllocationHost,
) -> *mut Queue {
    unsafe { create(ptr::null_mut(), on_put, data, h) }
}
unsafe fn child(parent: *mut Queue, h: *const AllocationHost) -> *mut Queue {
    unsafe {
        assert!((*parent).parent.is_null());
        (*parent).size = (*parent).size.wrapping_add(1);
        create(parent, None, ptr::null_mut(), h)
    }
}
unsafe fn free(q: *mut Queue, h: *const AllocationHost) {
    unsafe {
        assert!(!q.is_null());
        let head = ptr::addr_of_mut!((*q).headtail);
        let mut node = (*head).next;
        while node != head {
            let next = (*node).next;
            let item = node_data(node, h);
            if !(*q).parent.is_null() {
                let parent = (*item).data.item.parent_item;
                unlink(ptr::addr_of_mut!((*parent).node));
                free_item(parent, h);
            }
            unlink(node);
            free_item(item, h);
            node = next;
        }
        reovim_xfree(q.cast(), h);
    }
}
unsafe fn empty(q: *mut Queue, _: *const AllocationHost) -> bool {
    unsafe {
        assert!(!q.is_null());
        (*q).headtail.next == ptr::addr_of_mut!((*q).headtail)
    }
}
unsafe fn item_event(item: *mut Item, remove: bool, h: *const AllocationHost) -> Event {
    unsafe {
        assert!(!item.is_null());
        if (*item).link {
            let linked = (*item).data.queue;
            assert!(!empty(linked, h));
            let child = node_data((*linked).headtail.next, h);
            let event = (*child).data.item.event;
            if remove {
                unlink(ptr::addr_of_mut!((*child).node));
                free_item(child, h);
            }
            event
        } else {
            let parent = (*item).data.item.parent_item;
            if remove && !parent.is_null() {
                unlink(ptr::addr_of_mut!((*parent).node));
                free_item(parent, h);
                (*item).data.item.parent_item = ptr::null_mut();
            }
            (*item).data.item.event
        }
    }
}
unsafe fn remove(q: *mut Queue, h: *const AllocationHost) -> Event {
    unsafe {
        assert!(!empty(q, h));
        let node = (*q).headtail.next;
        unlink(node);
        let item = node_data(node, h);
        assert!(!(*item).link || (*q).parent.is_null());
        let event = item_event(item, true, h);
        (*q).size = (*q).size.wrapping_sub(1);
        free_item(item, h);
        event
    }
}
unsafe fn get(q: *mut Queue, h: *const AllocationHost) -> Event {
    unsafe { if empty(q, h) { NIL } else { remove(q, h) } }
}
unsafe fn push(q: *mut Queue, event: Event, h: *const AllocationHost) {
    unsafe {
        let item = alloc_item(h);
        ptr::addr_of_mut!((*item).link).write(false);
        ptr::addr_of_mut!((*item).data).write(Data {
            item: ItemData {
                event,
                parent_item: ptr::null_mut(),
            },
        });
        append(
            ptr::addr_of_mut!((*q).headtail),
            ptr::addr_of_mut!((*item).node),
        );
        let parent = (*q).parent;
        if !parent.is_null() {
            let link = alloc_item(h);
            ptr::addr_of_mut!((*item).data.item.parent_item).write(link);
            ptr::addr_of_mut!((*link).link).write(true);
            ptr::addr_of_mut!((*link).data).write(Data { queue: q });
            append(
                ptr::addr_of_mut!((*parent).headtail),
                ptr::addr_of_mut!((*link).node),
            );
        }
        (*q).size = (*q).size.wrapping_add(1);
    }
}
unsafe fn put(q: *mut Queue, event: Event, h: *const AllocationHost) {
    unsafe {
        assert!(!q.is_null());
        push(q, event, h);
        let parent = (*q).parent;
        if !parent.is_null()
            && let Some(callback) = (*parent).on_put
        {
            callback(parent, (*parent).data);
        }
    }
}
unsafe fn move_events(destination: *mut Queue, source: *mut Queue, h: *const AllocationHost) {
    unsafe {
        if empty(source, h) {
            return;
        }
        // Root-only nodes need neither parent notification nor a new allocation.
        // Roots containing child links retain the original path.
        if source != destination && (*source).parent.is_null() && (*destination).parent.is_null() {
            let head = ptr::addr_of_mut!((*source).headtail);
            let mut node = (*head).next;
            let mut count = 0usize;
            while node != head && !(*node_data(node, h)).link {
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
        move_linked_events(destination, source, h);
    }
}
// Keep the established root splice path separate from callback-capable moves.
#[inline(never)]
unsafe fn move_linked_events(
    destination: *mut Queue,
    source: *mut Queue,
    h: *const AllocationHost,
) {
    unsafe {
        while !empty(source, h) {
            let source_node = (*source).headtail.next;
            let source_item = node_data(source_node, h);
            let (item, node, mut link) = if (*source_item).link {
                // Root extraction consumes the child's head without changing its
                // registered size, exactly as item_event/remove. Reuse both nodes.
                let child = (*source_item).data.queue;
                assert!(!empty(child, h));
                let node = (*child).headtail.next;
                let item = node_data(node, h);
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
                    free_item(link, h);
                    link = ptr::null_mut();
                }
            } else {
                if link.is_null() {
                    link = alloc_item(h);
                    ptr::addr_of_mut!((*link).link).write(true);
                }
                ptr::addr_of_mut!((*link).data).write(Data { queue: destination });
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
unsafe fn process(q: *mut Queue, h: *const AllocationHost) {
    unsafe {
        assert!(!q.is_null());
        while !empty(q, h) {
            let mut event = remove(q, h);
            if let Some(callback) = event.handler {
                callback(event.argv.as_mut_ptr());
            }
        }
    }
}
unsafe fn purge(q: *mut Queue, h: *const AllocationHost) {
    unsafe {
        assert!(!q.is_null());
        while !empty(q, h) {
            remove(q, h);
        }
    }
}
unsafe fn replace_parent(q: *mut Queue, parent: *mut Queue, h: *const AllocationHost) {
    unsafe {
        assert!(empty(q, h));
        (*q).parent = parent;
    }
}
unsafe fn size(q: *mut Queue, _: *const AllocationHost) -> usize {
    unsafe { (*q).size }
}
unsafe extern "C" fn oneshot(argv: *mut *mut c_void) {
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
            let h = (*data).allocation;
            reovim_xfree(data.cast(), h);
        }
    }
}
unsafe fn create_oneshot(event: Event, count: i32, h: *const AllocationHost) -> Event {
    unsafe {
        let data = reovim_xmalloc(mem::size_of::<Multicast>(), h).cast::<Multicast>();
        data.write(Multicast {
            event,
            fired: false,
            refcount: count,
            allocation: h,
        });
        let mut result = NIL;
        result.handler = Some(oneshot);
        result.argv[0] = data.cast();
        result
    }
}
macro_rules! export {
    ($name:ident,$kernel:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
        /// # Safety
        /// Queue/list storage and the allocation host are valid and externally synchronized.
        /// Callbacks obey Native lifetime contracts; the host outlives queued one-shot events.
        pub unsafe extern "C" fn $name($($arg:$ty,)*allocation:*const AllocationHost)->$ret {
            unsafe {$kernel($($arg,)*allocation)}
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

use crate::foundations::memory_retired::reovim_allocation_host;

macro_rules! c_entry {
    ($c_name:literal, $entry:ident, $kernel:ident, ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Retains Neovim's `event/multiqueue.c` C entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            unsafe { $kernel($($arg,)* &raw const reovim_allocation_host) }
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
crate::foundations::layout!(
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
        refcount,
        allocation
    }
);

#[cfg(test)]
mod tests {
    use super::*;

    fn freelist_len() -> usize {
        ITEM_FREELIST.with(|fl| fl.items.borrow().len())
    }

    #[test]
    fn item_freelist_reuses_caps_and_drains_cleanly() {
        let h = &raw const reovim_allocation_host;
        drain_item_freelist(h);
        assert_eq!(freelist_len(), 0);

        // SAFETY: `h` points to the static `reovim_allocation_host`; `root` and `child`
        // are owned exclusively by this test and freed before returning.
        unsafe {
            let root = reovim_multiqueue_new(None, ptr::null_mut(), h);
            let child = reovim_multiqueue_new_child(root, h);

            // 1. Push and pop repeatedly: freelist caches both item + link and reuses them.
            for i in 1usize..=256 {
                let mut ev = NIL;
                ev.argv[0] = i as *mut c_void;
                reovim_multiqueue_put_event(child, ev, h);
                let out = reovim_multiqueue_get(root, h);
                assert_eq!(out.argv[0] as usize, i);
                assert_eq!(freelist_len(), 2);
            }

            // 2. Burst > ITEM_FREELIST_CAP: FIFO ordering holds and freelist stays capped.
            let burst = ITEM_FREELIST_CAP + 32;
            for i in 1usize..=burst {
                let mut ev = NIL;
                ev.argv[0] = i as *mut c_void;
                reovim_multiqueue_put_event(child, ev, h);
            }
            for i in 1usize..=burst {
                let out = reovim_multiqueue_get(root, h);
                assert_eq!(out.argv[0] as usize, i);
            }
            assert_eq!(freelist_len(), ITEM_FREELIST_CAP);

            reovim_multiqueue_free(child, h);
            reovim_multiqueue_free(root, h);
        }

        // 3. Teardown drain releases all cached items back to the allocator.
        drain_item_freelist(h);
        assert_eq!(freelist_len(), 0);
    }
}
