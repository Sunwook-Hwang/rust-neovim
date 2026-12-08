//! Tag stack storage reuses canonical marks and Rust value/container owners.
use crate::safe_facade::{DictMut, ListRef, TypvalKind, TypvalRef};
use crate::value::{
    self, Dict, List,
    abi_types::{Mark, MarkView as View},
    mbyte::Position,
};
use core::{ffi::c_void, mem::MaybeUninit, ptr};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Entry {
    pub name: *mut u8,
    pub mark: Mark,
    pub current: i32,
    pub number: i32,
    pub user: *mut u8,
}

pub(super) const CAPACITY: i32 = 20;
pub(super) const MAX_LINE: i32 = i32::MAX;

/// Safe mutable view over a window's fixed-capacity 20-entry tag stack.
struct TagStack<'a> {
    entries: &'a mut [Entry; CAPACITY as usize],
    len: &'a mut i32,
    index: &'a mut i32,
}

impl<'a> TagStack<'a> {
    /// Borrows the tag stack fields from a live `win_T*`.
    ///
    /// # Safety
    /// `w` must point to a valid, exclusively accessible `win_T` for `'a` whose
    /// `WINDOW_STACK`, `WINDOW_LENGTH`, and `WINDOW_INDEX` fields are disjoint.
    #[inline]
    unsafe fn from_window(w: *mut c_void) -> Self {
        let base = w.cast::<u8>();
        // SAFETY: The three window offsets are distinct fields of `win_T`.
        unsafe {
            let entries = &mut *base
                .add(super::function::WINDOW_STACK)
                .cast::<[Entry; CAPACITY as usize]>();
            let len = &mut *base.add(super::function::WINDOW_LENGTH).cast::<i32>();
            let index = &mut *base.add(super::function::WINDOW_INDEX).cast::<i32>();
            Self {
                entries,
                len,
                index,
            }
        }
    }

    #[inline]
    fn active_entries(&self) -> &[Entry] {
        let n = (*self.len).clamp(0, CAPACITY) as usize;
        &self.entries[..n]
    }

    fn clear_with(&mut self, mut free_entry: impl FnMut(&mut Entry)) {
        let n = (*self.len).clamp(0, CAPACITY) as usize;
        for entry in &mut self.entries[..n] {
            free_entry(entry);
        }
        *self.len = 0;
        *self.index = 0;
    }

    fn shift_with(&mut self, mut free_entry: impl FnMut(&mut Entry)) {
        let n = (*self.len).clamp(0, CAPACITY) as usize;
        if n == 0 {
            return;
        }
        free_entry(&mut self.entries[0]);
        self.entries.copy_within(1..n, 0);
        *self.len -= 1;
    }

    fn truncate_to_index_with(&mut self, mut free_entry: impl FnMut(&mut Entry)) {
        let idx = *self.index;
        let mut len = *self.len;
        while idx < len {
            len -= 1;
            free_entry(&mut self.entries[len as usize]);
        }
        *self.len = len;
    }

    #[allow(clippy::too_many_arguments)]
    fn push_with(
        &mut self,
        name: *mut u8,
        number: i32,
        current: i32,
        position: Position,
        file: i32,
        user: *mut u8,
        free_entry: impl FnMut(&mut Entry),
    ) {
        let mut idx = *self.len;
        if idx >= CAPACITY {
            self.shift_with(free_entry);
            idx = CAPACITY - 1;
        }
        *self.len += 1;
        let e = &mut self.entries[idx as usize];
        e.name = name;
        e.number = number;
        e.current = current.max(0);
        e.mark.position = position;
        e.mark.number = file;
        e.mark.view = View {
            top_offset: MAX_LINE,
            skipcol: 0,
        };
        e.user = user;
    }
}

unsafe fn error(code: i32) {
    let msg = if code == 0 {
        c"E986: Cannot modify the tag stack within tagfunc"
    } else {
        c"E714: List required"
    };
    // SAFETY: `msg` is a static NUL-terminated error message.
    unsafe {
        crate::message::reovim_emsg(msg.as_ptr().cast());
    }
}

// Immutable literal hashes avoid recomputation; table and values stay live.
const fn key_hash(key: &[u8]) -> usize {
    let mut hash = 0usize;
    let mut i = 0;
    while i < key.len() {
        hash = hash.wrapping_mul(101).wrapping_add(key[i] as usize);
        i += 1;
    }
    hash
}
const FROM_HASH: usize = key_hash(b"from");
const ITEMS_HASH: usize = key_hash(b"items");
const CURIDX_HASH: usize = key_hash(b"curidx");
const TAGNAME_HASH: usize = key_hash(b"tagname");
const BUFNR_HASH: usize = key_hash(b"bufnr");
const MATCHNR_HASH: usize = key_hash(b"matchnr");
const USER_DATA_HASH: usize = key_hash(b"user_data");

pub(crate) unsafe fn reovim_tag_stack_free(item: *mut Entry) {
    // SAFETY: Caller passes a valid `Entry` pointer whose `name`/`user` are owned allocations or NULL.
    unsafe {
        crate::allocation::xfree((*item).name.cast());
        (*item).name = ptr::null_mut();
        crate::allocation::xfree((*item).user.cast());
        (*item).user = ptr::null_mut();
    }
}

unsafe fn details(e: &Entry, out: &mut DictMut<'_>) {
    // SAFETY: `e.name` and optional `e.user` are NUL-terminated; `list` is owned by `out`.
    unsafe {
        out.add_cstr_ptr("tagname", e.name);
        out.add_number("matchnr", i64::from(e.current.wrapping_add(1)));
        out.add_number("bufnr", i64::from(e.number));
        if !e.user.is_null() {
            out.add_cstr_ptr("user_data", e.user);
        }
        let list = value::reovim_tv_list_alloc(4);
        out.add_list_ptr("from", list);
        value::reovim_tv_list_append_number(
            list,
            i64::from(if e.mark.number != -1 {
                e.mark.number
            } else {
                0
            }),
        );
        value::reovim_tv_list_append_number(list, i64::from(e.mark.position.line));
        value::reovim_tv_list_append_number(
            list,
            i64::from(if e.mark.position.col == i32::MAX {
                i32::MAX
            } else {
                e.mark.position.col.wrapping_add(1)
            }),
        );
        value::reovim_tv_list_append_number(list, i64::from(e.mark.position.extra));
    }
}

pub(crate) unsafe fn reovim_tag_stack_get(w: *mut c_void, out_ptr: *mut Dict) {
    // SAFETY: `w` is a valid `win_T*` and `out_ptr` is a valid mutable `Dict*`.
    unsafe {
        let stack = TagStack::from_window(w);
        let mut out = DictMut::from_mut_ptr(out_ptr).expect("non-null output dict");
        out.add_number("length", i64::from(*stack.len));
        out.add_number("curidx", i64::from((*stack.index).wrapping_add(1)));
        let list = value::reovim_tv_list_alloc(2);
        out.add_list_ptr("items", list);
        for entry in stack.active_entries() {
            let d_ptr = value::reovim_tv_dict_alloc();
            value::reovim_tv_list_append_dict(list, d_ptr);
            let mut item_dict = DictMut::from_mut_ptr(d_ptr).expect("tv_dict_alloc non-null");
            details(entry, &mut item_dict);
        }
    }
}

unsafe fn add_list(stack: &mut TagStack<'_>, list: *mut List) {
    // SAFETY: `list`, when non-null, is a valid `list_T` on the editor main thread.
    unsafe {
        let num_buf = super::retired::dict_number_buffer_ptr();
        let Some(list_ref) = ListRef::from_ptr(list) else {
            return;
        };
        for tv in list_ref.iter() {
            let Some(d) = tv.as_dict_ptr() else {
                continue;
            };
            let from = value::dict_find_known(d, c"from".as_ptr().cast(), 4, FROM_HASH);
            if from.is_null() {
                continue;
            }
            let mut pos = MaybeUninit::<Position>::uninit();
            let mut file = MaybeUninit::<i32>::uninit();
            if crate::upcalls_l4_eval::reovim_upcall_l4e_e_list2fpos(
                ptr::addr_of_mut!((*from).value),
                pos.as_mut_ptr().cast(),
                file.as_mut_ptr(),
                ptr::null_mut(),
                false,
            ) == 1
            {
                let name = value::dict_owned_string_known(
                    d,
                    c"tagname".as_ptr().cast(),
                    7,
                    TAGNAME_HASH,
                    num_buf,
                );
                if !name.is_null() {
                    let mut pos = pos.assume_init();
                    if pos.col > 0 {
                        pos.col -= 1;
                    }
                    let number =
                        value::dict_number_known(d, c"bufnr".as_ptr().cast(), 5, BUFNR_HASH) as i32;
                    let current =
                        (value::dict_number_known(d, c"matchnr".as_ptr().cast(), 7, MATCHNR_HASH)
                            as i32)
                            .wrapping_sub(1);
                    let user = value::dict_owned_string_known(
                        d,
                        c"user_data".as_ptr().cast(),
                        9,
                        USER_DATA_HASH,
                        num_buf,
                    );
                    stack.push_with(name, number, current, pos, file.assume_init(), user, |e| {
                        reovim_tag_stack_free(e)
                    });
                }
            }
        }
    }
}

pub(crate) unsafe fn reovim_tag_stack_set(w: *mut c_void, d: *const Dict, action: i32) -> i32 {
    // SAFETY: `w` and `d` obey the `settagstack()` main-thread contract.
    unsafe {
        if *super::retired::tfu_in_use.get() {
            error(0);
            return 0;
        }
        let mut list = ptr::null_mut();
        let di = value::dict_find_known(d, c"items".as_ptr().cast(), 5, ITEMS_HASH);
        if !di.is_null() {
            let tv = TypvalRef::from_ref(&(*di).value);
            if tv.kind() != TypvalKind::List {
                error(1);
                return 0;
            }
            list = (*di).value.data.list;
        }
        let mut stack = TagStack::from_window(w);
        let di = value::dict_find_known(d, c"curidx".as_ptr().cast(), 6, CURIDX_HASH);
        if !di.is_null() {
            let idx = (TypvalRef::from_ref(&(*di).value)
                .get_number_checked()
                .unwrap_or(0) as i32)
                .wrapping_sub(1);
            *stack.index = idx.clamp(0, *stack.len);
        }
        if action == i32::from(b't') {
            stack.truncate_to_index_with(|e| reovim_tag_stack_free(e));
        }
        if !list.is_null() {
            if action == i32::from(b'r') {
                stack.clear_with(|e| reovim_tag_stack_free(e));
            }
            add_list(&mut stack, list);
            *stack.index = *stack.len;
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_entry() -> Entry {
        Entry {
            name: ptr::null_mut(),
            mark: Mark {
                position: Position {
                    line: 0,
                    col: 0,
                    extra: 0,
                },
                number: 0,
                view: View {
                    top_offset: 0,
                    skipcol: 0,
                },
                timestamp: 0,
                additional: ptr::null_mut(),
            },
            current: 0,
            number: 0,
            user: ptr::null_mut(),
        }
    }

    #[test]
    fn tag_stack_push_shift_truncate_and_clear() {
        let mut entries = [empty_entry(); CAPACITY as usize];
        let mut len = 0;
        let mut index = 0;
        let mut freed = Vec::new();
        let mut stack = TagStack {
            entries: &mut entries,
            len: &mut len,
            index: &mut index,
        };

        for i in 1..=22 {
            let pos = Position {
                line: i,
                col: 0,
                extra: 0,
            };
            stack.push_with(ptr::null_mut(), i, -1, pos, i, ptr::null_mut(), |e| {
                freed.push(e.number);
                e.number = 0;
            });
        }
        assert_eq!(*stack.len, CAPACITY);
        assert_eq!(freed, vec![1, 2]);
        assert_eq!(stack.active_entries()[0].number, 3);
        assert_eq!(stack.active_entries()[19].number, 22);
        assert_eq!(stack.active_entries()[19].current, 0);

        *stack.index = 18;
        stack.truncate_to_index_with(|e| freed.push(e.number));
        assert_eq!(*stack.len, 18);
        assert_eq!(&freed[2..], &[22, 21]);

        stack.clear_with(|e| e.number = 0);
        assert_eq!(*stack.len, 0);
        assert_eq!(*stack.index, 0);
    }
}
