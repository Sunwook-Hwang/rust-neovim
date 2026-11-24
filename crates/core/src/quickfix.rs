//! Quickfix list and history ownership. Native window and buffer services retain their owners.
pub mod adjacent;
pub mod buffer;
pub mod command;
pub mod control;
pub mod display;
pub mod dummy;
pub mod flow;
pub mod help;
pub mod input;
pub mod intake;
pub mod jump;
pub mod lifecycle;
pub mod make;
pub mod navigation;
pub mod open;
pub mod parser;
pub mod properties;
pub mod render;
pub mod retired;
pub mod setters;
pub mod vimgrep;
pub mod window_state;
use crate::value::{self, Callback, Value, ValueHost, expression::ExpressionHost};
use core::{ffi::c_void, mem::size_of, ptr};
#[repr(C)]
pub struct Directory {
    pub next: *mut Directory,
    pub name: *mut u8,
}
#[repr(C)]
pub struct Entry {
    pub next: *mut Entry,
    pub previous: *mut Entry,
    pub line: i32,
    pub end_line: i32,
    pub buffer: i32,
    pub column: i32,
    pub end_column: i32,
    pub number: i32,
    pub module: *mut u8,
    pub filename: *mut u8,
    pub pattern: *mut u8,
    pub text: *mut u8,
    pub visual: i8,
    pub cleared: i8,
    pub kind: i8,
    pub user: Value,
    pub valid: i8,
}
#[repr(C)]
pub struct List {
    pub id: u32,
    pub kind: i32,
    pub first: *mut Entry,
    pub last: *mut Entry,
    pub current: *mut Entry,
    pub count: i32,
    pub index: i32,
    pub none_valid: bool,
    pub has_user: bool,
    pub title: *mut u8,
    pub context: *mut Value,
    pub callback: Callback,
    pub directories: *mut Directory,
    pub directory: *mut u8,
    pub files: *mut Directory,
    pub filename: *mut u8,
    pub multiline: bool,
    pub ignore: bool,
    pub scan: bool,
    pub changed: i32,
}
#[repr(C)]
pub struct Stack {
    pub refs: i32,
    pub count: i32,
    pub current: i32,
    pub capacity: i32,
    pub lists: *mut List,
    pub kind: i32,
    pub buffer: i32,
}
#[repr(C)]
pub struct Delete {
    pub next: *mut Delete,
    pub stack: *mut Stack,
}
pub(crate) const OFF_WIN_LL: usize = 10928;
pub(crate) const OFF_WIN_LL_REF: usize = 10936;

#[repr(transparent)]
pub struct Host(pub(super) u8);
impl Host {
    #[inline(always)]
    pub(crate) fn values(&self) -> *const ValueHost {
        &raw const retired::reovim_value_host
    }
    #[inline(always)]
    pub(crate) fn expression(&self) -> *const ExpressionHost {
        (&raw const retired::reovim_expression_host).cast()
    }
    #[inline(always)]
    pub(crate) fn actual(&self) -> *mut Stack {
        (&raw mut retired::ql_info_actual).cast()
    }
    #[inline(always)]
    pub(crate) fn global(&self) -> *mut *mut Stack {
        &raw mut retired::ql_info
    }
    #[inline(always)]
    pub(crate) fn last_id(&self) -> *mut u32 {
        &raw mut retired::last_qf_id
    }
    #[inline(always)]
    pub(crate) fn busy(&self) -> *mut i32 {
        &raw mut retired::quickfix_busy
    }
    #[inline(always)]
    pub(crate) fn delete_queue(&self) -> *mut *mut Delete {
        &raw mut retired::qf_delq_head
    }
    #[inline(always)]
    pub(crate) const fn abort_on_internal(&self) -> bool {
        false
    }
}
pub(super) unsafe fn try_shorten_fname(path: *mut u8) -> *mut u8 {
    unsafe {
        let paths = crate::paths::native_paths();
        let mut dir = [0u8; 4096];
        let mut result = path;
        if paths.cwd(dir.as_mut_ptr(), dir.len()) != 0 {
            let suffix = paths.shorten(path, dir.as_mut_ptr());
            if !suffix.is_null() && *suffix != 0 {
                result = suffix;
            }
        }
        result
    }
}
unsafe fn clear_directory(h: &Host, slot: *mut *mut Directory) {
    unsafe {
        while !(*slot).is_null() {
            let d = *slot;
            *slot = (*d).next;
            ((*h.values()).free)((*d).name.cast());
            ((*h.values()).free)(d.cast());
        }
    }
}
unsafe fn free_items(h: &Host, list: *mut List) {
    unsafe {
        let mut stop = false;
        while (*list).count != 0 && !(*list).first.is_null() {
            let e = (*list).first;
            let next = (*e).next;
            if !stop {
                let v = &*h.values();
                (v.free)((*e).filename.cast());
                (v.free)((*e).module.cast());
                (v.free)((*e).text.cast());
                (v.free)((*e).pattern.cast());
                value::clear_value(v, &raw mut (*e).user);
                stop = e == next;
                (v.free)(e.cast());
                if stop {
                    (*list).count = 1;
                } else {
                    (*list).first = next;
                }
            }
            (*list).count -= 1;
        }
        (*list).first = ptr::null_mut();
        (*list).current = ptr::null_mut();
        (*list).index = 0;
        (*list).last = ptr::null_mut();
        (*list).none_valid = true;
        clear_directory(h, &raw mut (*list).directories);
        (*list).directory = ptr::null_mut();
        clear_directory(h, &raw mut (*list).files);
        (*list).filename = ptr::null_mut();
        (*list).multiline = false;
        (*list).ignore = false;
        (*list).scan = false;
    }
}
unsafe fn free_list(h: &Host, list: *mut List) {
    unsafe {
        free_items(h, list);
        ((*h.values()).free)((*list).title.cast());
        (*list).title = ptr::null_mut();
        value::reovim_tv_free(h.values(), (*list).context);
        (*list).context = ptr::null_mut();
        value::expression::reovim_callback_free(h.expression(), &raw mut (*list).callback);
        (*list).id = 0;
        (*list).changed = 0;
    }
}
unsafe fn get_list(stack: *mut Stack, index: i32) -> *mut List {
    unsafe { (*stack).lists.add(index as usize) }
}
unsafe fn free_stack_items(h: &Host, stack: *mut Stack) {
    unsafe {
        let mut i = 0;
        while i < (*stack).count {
            free_list(h, get_list(stack, i));
            i += 1;
        }
    }
}
unsafe fn free_stack(h: &Host, stack: *mut Stack) {
    unsafe {
        free_stack_items(h, stack);
        ((*h.values()).free)((*stack).lists.cast());
        ((*h.values()).free)(stack.cast());
    }
}
unsafe fn title(h: &Host, list: *mut List, text: *const u8) {
    unsafe {
        ((*h.values()).free)((*list).title.cast());
        (*list).title = ptr::null_mut();
        if text.is_null() {
            return;
        }
        let len = crate::text::length(text) + 1;
        let p = ((*h.values()).malloc)(len + 1).cast::<u8>();
        *p.add(len) = 0;
        (*list).title = p;
        // The length includes the source terminator; keep the extra allocated NUL.
        ptr::copy_nonoverlapping(text, p, len);
    }
}
unsafe fn pop(h: &Host, stack: *mut Stack, adjust: bool) {
    unsafe {
        free_list(h, (*stack).lists);
        ptr::copy(
            (*stack).lists.add(1),
            (*stack).lists,
            ((*stack).count - 1) as usize,
        );
        ptr::write_bytes(get_list(stack, (*stack).count - 1), 0, 1);
        if adjust {
            (*stack).count -= 1;
            (*stack).current = if (*stack).current == 0 {
                (*stack).count - 1
            } else {
                (*stack).current - 1
            };
        }
    }
}
unsafe fn new_list(h: &Host, stack: *mut Stack, text: *const u8) {
    unsafe {
        while (*stack).count > (*stack).current + 1 {
            (*stack).count -= 1;
            free_list(h, get_list(stack, (*stack).count));
        }
        if (*stack).count == (*stack).capacity {
            pop(h, stack, false);
            (*stack).current = (*stack).count - 1;
        } else {
            (*stack).current = (*stack).count;
            (*stack).count += 1;
        }
        let list = get_list(stack, (*stack).current);
        ptr::write_bytes(list, 0, 1);
        title(h, list, text);
        (*list).kind = (*stack).kind;
        *h.last_id() = (*h.last_id()).wrapping_add(1);
        (*list).id = *h.last_id();
        (*list).has_user = false;
    }
}
unsafe fn alloc_lists(h: &Host, n: i32) -> *mut List {
    unsafe { ((*h.values()).calloc)(n as usize, size_of::<List>()).cast() }
}
unsafe fn alloc_stack(h: &Host, kind: i32, n: i32) -> *mut Stack {
    unsafe {
        let stack = if kind == 0 {
            h.actual()
        } else {
            let p = ((*h.values()).calloc)(1, size_of::<Stack>()).cast::<Stack>();
            (*p).refs += 1;
            p
        };
        (*stack).kind = kind;
        (*stack).buffer = 0;
        (*stack).lists = alloc_lists(h, n);
        (*stack).capacity = n;
        stack
    }
}
unsafe fn resize(h: &Host, stack: *mut Stack, n: i32) {
    unsafe {
        if n == (*stack).capacity {
            return;
        }
        if n < (*stack).capacity && n < (*stack).count {
            let remove = (*stack).count - n;
            for _ in 0..remove {
                pop(h, stack, true);
            }
        }
        let p = crate::allocation::xrealloc((*stack).lists.cast(), size_of::<List>() * n as usize)
            .cast::<List>();
        if n > (*stack).capacity {
            ptr::write_bytes(
                p.add((*stack).capacity as usize),
                0,
                (n - (*stack).capacity) as usize,
            );
        }
        (*stack).lists = p;
        (*stack).capacity = n;
        buffer::reovim_qf_buffer_update_native(stack, ptr::null_mut());
    }
}
unsafe fn queue_delete(h: &Host, stack: *mut Stack) {
    unsafe {
        let p = ((*h.values()).malloc)(size_of::<Delete>()).cast::<Delete>();
        (*p).stack = stack;
        (*p).next = *h.delete_queue();
        *h.delete_queue() = p;
    }
}
unsafe fn free_location(h: &Host, slot: *mut *mut Stack) {
    unsafe {
        let stack = *slot;
        if stack.is_null() {
            return;
        }
        *slot = ptr::null_mut();
        if *h.busy() > 0 {
            queue_delete(h, stack);
            return;
        }
        (*stack).refs -= 1;
        if (*stack).refs < 1 {
            dummy::reovim_qf_dummy_wipe_stack_native(stack);
            free_stack(h, stack);
        }
    }
}
unsafe fn decrement_busy(h: &Host) {
    unsafe {
        *h.busy() -= 1;
        if *h.busy() == 0 {
            while !(*h.delete_queue()).is_null() {
                let p = *h.delete_queue();
                *h.delete_queue() = (*p).next;
                free_location(h, &raw mut (*p).stack);
                ((*h.values()).free)(p.cast());
            }
        }
        if h.abort_on_internal() && *h.busy() < 0 {
            crate::message::emsg(c"quickfix_busy has become negative".as_ptr().cast());
            std::process::abort();
        }
    }
}
unsafe fn id_index(stack: *const Stack, id: u32) -> i32 {
    unsafe {
        let mut i = 0;
        while i < (*stack).count {
            if (*(*stack).lists.add(i as usize)).id == id {
                return i;
            }
            i += 1;
        }
        -1
    }
}
unsafe fn restore(stack: *mut Stack, id: u32) -> i32 {
    unsafe {
        if (*get_list(stack, (*stack).current)).id == id {
            return 1;
        }
        let i = id_index(stack, id);
        if i < 0 {
            return 0;
        }
        (*stack).current = i;
        1
    }
}
unsafe fn free_all(h: &Host, window: *mut c_void) {
    unsafe {
        let stack = *h.global();
        if window.is_null() {
            if !stack.is_null() {
                free_stack_items(h, stack);
            }
        } else {
            free_location(h, window.cast::<u8>().add(OFF_WIN_LL).cast());
            free_location(h, window.cast::<u8>().add(OFF_WIN_LL_REF).cast());
        }
    }
}
macro_rules! export {($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Native quickfix structures and their owned fields obey the original lifetime/refcount contract.
pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const Host)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_qf_clear_directory,clear_directory,(slot:*mut *mut Directory)->());
export!(reovim_qf_free_items,free_items,(list:*mut List)->());
export!(reovim_qf_free_list,free_list,(list:*mut List)->());
export!(reovim_qf_free_stack_items,free_stack_items,(stack:*mut Stack)->());
export!(reovim_qf_free_stack,free_stack,(stack:*mut Stack)->());
export!(reovim_qf_title,title,(list:*mut List,text:*const u8)->());
export!(reovim_qf_pop,pop,(stack:*mut Stack,adjust:bool)->());
export!(reovim_qf_new_list,new_list,(stack:*mut Stack,text:*const u8)->());
export!(reovim_qf_alloc_lists,alloc_lists,(n:i32)->*mut List);
export!(reovim_qf_alloc_stack,alloc_stack,(kind:i32,n:i32)->*mut Stack);
export!(reovim_qf_resize,resize,(stack:*mut Stack,n:i32)->());
export!(reovim_qf_queue_delete,queue_delete,(stack:*mut Stack)->());
export!(reovim_qf_free_location,free_location,(slot:*mut *mut Stack)->());
export!(reovim_qf_decrement_busy,decrement_busy,()->());
export!(reovim_qf_free_all,free_all,(window:*mut c_void)->());

/// # Safety
/// The optional stack is a live Native quickfix stack.
pub unsafe extern "C" fn reovim_qf_stack_empty(stack: *const Stack) -> bool {
    unsafe { stack.is_null() || (*stack).count <= 0 }
}
/// # Safety
/// The optional list is a live Native quickfix list.
pub unsafe extern "C" fn reovim_qf_list_empty(list: *const List) -> bool {
    unsafe { list.is_null() || (*list).count <= 0 }
}
/// # Safety
/// The optional list is a live Native quickfix list.
pub unsafe extern "C" fn reovim_qf_list_valid(list: *const List) -> bool {
    unsafe { !reovim_qf_list_empty(list) && !(*list).none_valid }
}
/// # Safety
/// The index belongs to the stack's allocated history array.
pub unsafe extern "C" fn reovim_qf_get_list(stack: *mut Stack, index: i32) -> *mut List {
    unsafe { get_list(stack, index) }
}
/// # Safety
/// The current index belongs to the stack's allocated history array.
pub unsafe extern "C" fn reovim_qf_current_list(stack: *mut Stack) -> *mut List {
    unsafe { get_list(stack, (*stack).current) }
}
/// # Safety
/// The list remains live while its tick is updated.
pub unsafe extern "C" fn reovim_qf_changed(list: *mut List) {
    unsafe { (*list).changed = (*list).changed.wrapping_add(1) }
}
/// # Safety
/// The initialized history array is live for the duration of the lookup.
pub unsafe extern "C" fn reovim_qf_id_index(stack: *const Stack, id: u32) -> i32 {
    unsafe { id_index(stack, id) }
}
/// # Safety
/// The history's current index and initialized lists obey the Native contract.
pub unsafe extern "C" fn reovim_qf_restore(stack: *mut Stack, id: u32) -> i32 {
    unsafe { restore(stack, id) }
}
/// # Safety
/// The editor owns the busy counter on its single thread.
pub unsafe extern "C" fn reovim_qf_increment_busy(host: *const Host) {
    unsafe { *(*host).busy() += 1 }
}
/// # Safety
/// Initialization is called once using the validated 'chistory' capacity.
pub unsafe extern "C" fn reovim_qf_init_stack(n: i32, host: *const Host) {
    unsafe {
        let h = &*host;
        *h.global() = alloc_stack(h, 0, n)
    }
}
/// # Safety
/// The global quickfix stack has already been initialized.
pub unsafe extern "C" fn reovim_qf_stack_buffer(host: *const Host) -> i32 {
    unsafe {
        let stack = *(*host).global();
        assert!(!stack.is_null());
        (*stack).buffer
    }
}
/// # Safety
/// The initialized stack and validated capacity follow the Native resize contract.
pub unsafe extern "C" fn reovim_qf_resize_global(n: i32, host: *const Host) {
    unsafe {
        let h = &*host;
        let stack = *h.global();
        assert!(!stack.is_null());
        resize(h, stack, n)
    }
}
crate::foundations::layout!(
    reovim_qf_ownership_layout,
    Directory { next, name },
    Entry {
        next,
        previous,
        line,
        end_line,
        buffer,
        column,
        end_column,
        number,
        module,
        filename,
        pattern,
        text,
        visual,
        cleared,
        kind,
        user,
        valid
    },
    List {
        id,
        kind,
        first,
        last,
        current,
        count,
        index,
        none_valid,
        has_user,
        title,
        context,
        callback,
        directories,
        directory,
        files,
        filename,
        multiline,
        ignore,
        scan,
        changed
    },
    Stack {
        refs,
        count,
        current,
        capacity,
        lists,
        kind,
        buffer
    },
    Delete { next, stack }
);
