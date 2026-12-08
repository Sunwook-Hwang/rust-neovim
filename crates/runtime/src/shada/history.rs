//! ShaDa entry ownership and bounded, timestamp-ordered history merging.
use super::*;
use crate::{
    decoration::ApiDict,
    value::abi_types::HistoryEntry,
    value::{Value, control::clear::tv_clear},
};
use core::mem;
use reovim_ui::api::helpers::{api_free_dict, api_free_string};
use std::collections::HashMap;

#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Search {
    pub fields: u64,
    pub magic: bool,
    pub smartcase: bool,
    pub has_offset: bool,
    pub at_end: bool,
    pub last: bool,
    pub substitute: bool,
    pub highlight: bool,
    pub backward: bool,
    pub offset: i64,
    pub pattern: ApiString,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Mark {
    pub name: u8,
    pub position: [i32; 3],
    pub filename: *mut u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct History {
    pub kind: u8,
    pub text: *mut u8,
    pub separator: u8,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Register {
    pub name: u8,
    pub kind: i32,
    pub contents: *mut ApiString,
    pub unnamed: bool,
    pub count: usize,
    pub width: usize,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Variable {
    pub name: *mut u8,
    pub value: Value,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Unknown {
    pub kind: u64,
    pub bytes: *mut u8,
    pub len: usize,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Buffer {
    pub pos: [i32; 3],
    pub filename: *mut u8,
    pub extra: Native,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Buffers {
    pub count: usize,
    pub items: *mut Buffer,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) union Data {
    pub header: ApiDict,
    pub mark: Mark,
    pub search: Search,
    pub history: History,
    pub reg: Register,
    pub variable: Variable,
    pub unknown: Unknown,
    pub substitution: *mut u8,
    pub buffers: Buffers,
}
#[repr(C)]
#[derive(Copy, Clone)]
pub(super) struct Entry {
    pub kind: i32,
    pub owned: bool,
    pub timestamp: u64,
    pub data: Data,
    pub extra: Native,
}
impl Entry {
    pub(super) const fn zeroed() -> Self {
        Self {
            kind: 0,
            owned: false,
            timestamp: 0,
            data: Data {
                substitution: ptr::null_mut(),
            },
            extra: ptr::null_mut(),
        }
    }
}
impl Default for Entry {
    fn default() -> Self {
        Self::zeroed()
    }
}

struct Slot {
    entry: Entry,
    key: Vec<u8>,
    next: Option<usize>,
    prev: Option<usize>,
}

/// Safe Rust indexed doubly-linked list with O(1) text deduplication and bounded eviction.
#[derive(Default)]
pub(super) struct List {
    slots: Vec<Slot>,
    first: Option<usize>,
    last: Option<usize>,
    free: Option<usize>,
    pub(super) limit: usize,
    length: usize,
    by_text: HashMap<Vec<u8>, usize>,
}

impl List {
    pub(super) fn init(&mut self, limit: usize) {
        self.slots.clear();
        self.slots.reserve(limit.min(1024));
        self.first = None;
        self.last = None;
        self.free = None;
        self.limit = limit;
        self.length = 0;
        self.by_text.clear();
    }

    pub(super) fn clear(&mut self) {
        self.slots.clear();
        self.first = None;
        self.last = None;
        self.free = None;
        self.length = 0;
        self.by_text.clear();
    }

    pub(super) fn get_by_text(&self, key: &[u8]) -> Option<usize> {
        self.by_text.get(key).copied()
    }

    pub(super) fn entry_at(&self, idx: usize) -> &Entry {
        &self.slots[idx].entry
    }

    pub(super) fn replace_entry(&mut self, idx: usize, entry: Entry) -> Entry {
        mem::replace(&mut self.slots[idx].entry, entry)
    }

    pub(super) fn remove(&mut self, idx: usize) -> Entry {
        let removed_key = mem::take(&mut self.slots[idx].key);
        let removed_idx = self.by_text.remove(&removed_key);
        debug_assert_eq!(removed_idx, Some(idx));
        let next = self.slots[idx].next;
        let prev = self.slots[idx].prev;
        if let Some(n) = next {
            self.slots[n].prev = prev;
        } else {
            self.last = prev;
        }
        if let Some(p) = prev {
            self.slots[p].next = next;
        } else {
            self.first = next;
        }
        self.slots[idx].next = self.free;
        self.slots[idx].prev = None;
        self.free = Some(idx);
        self.length -= 1;
        mem::take(&mut self.slots[idx].entry)
    }

    pub(super) fn find_insert_after(&self, timestamp: u64) -> Option<usize> {
        let mut cur = self.last;
        while let Some(idx) = cur {
            if self.slots[idx].entry.timestamp <= timestamp {
                break;
            }
            cur = self.slots[idx].prev;
        }
        cur
    }

    pub(super) fn insert_after(
        &mut self,
        mut after: Option<usize>,
        key: Vec<u8>,
        entry: Entry,
    ) -> Option<Entry> {
        let mut evicted = None;
        if self.length == self.limit
            && let Some(first_idx) = self.first
        {
            if after == Some(first_idx) {
                after = None;
            }
            evicted = Some(self.remove(first_idx));
        }
        let idx = if let Some(free_idx) = self.free {
            self.free = self.slots[free_idx].next;
            self.slots[free_idx] = Slot {
                entry,
                key: key.clone(),
                next: None,
                prev: after,
            };
            free_idx
        } else {
            let idx = self.slots.len();
            self.slots.push(Slot {
                entry,
                key: key.clone(),
                next: None,
                prev: after,
            });
            idx
        };
        self.by_text.entry(key).or_insert(idx);
        self.length += 1;
        let next = match after {
            None => {
                let old_first = self.first;
                self.first = Some(idx);
                old_first
            }
            Some(a) => {
                let old_next = self.slots[a].next;
                self.slots[a].next = Some(idx);
                old_next
            }
        };
        self.slots[idx].next = next;
        match next {
            None => self.last = Some(idx),
            Some(n) => self.slots[n].prev = Some(idx),
        }
        evicted
    }

    pub(super) fn ordered_indices(&self) -> Vec<usize> {
        let mut out = Vec::with_capacity(self.length);
        let mut cur = self.first;
        while let Some(idx) = cur {
            out.push(idx);
            cur = self.slots[idx].next;
        }
        out
    }

    pub(super) fn entry_mut(&mut self, idx: usize) -> &mut Entry {
        &mut self.slots[idx].entry
    }
}

pub(super) struct Merger {
    pub(super) list: List,
    merging: bool,
    reading: bool,
    iter: *const c_void,
    last: Entry,
    kind: u8,
}
impl Default for Merger {
    fn default() -> Self {
        Self {
            list: List::default(),
            merging: false,
            reading: false,
            iter: ptr::null(),
            last: Entry::zeroed(),
            kind: 0,
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_free_shada_entry(p: *mut Entry) {
    // SAFETY: Caller supplies a nullable `Entry` whose owned pointers were allocated via `xmalloc`/API.
    unsafe {
        if p.is_null() || !(*p).owned {
            return;
        }
        let e = &mut *p;
        match e.kind {
            -1 => xfree(e.data.unknown.bytes.cast()),
            0 => {}
            1 => api_free_dict(e.data.header),
            2 => api_free_string(e.data.search.pattern),
            3 => xfree(e.data.substitution.cast()),
            4 => xfree(e.data.history.text.cast()),
            5 => {
                let r = e.data.reg;
                for i in 0..r.count {
                    api_free_string(*r.contents.add(i));
                }
                xfree(r.contents.cast());
            }
            6 => {
                xfree(e.data.variable.name.cast());
                tv_clear(&raw mut e.data.variable.value);
            }
            7 | 8 | 10 | 11 => xfree(e.data.mark.filename.cast()),
            9 => {
                let v = e.data.buffers;
                for i in 0..v.count {
                    let b = *v.items.add(i);
                    xfree(b.filename.cast());
                    xfree(b.extra.cast());
                }
                xfree(v.items.cast());
            }
            _ => {}
        }
        xfree(e.extra.cast());
        e.extra = ptr::null_mut();
    }
}
unsafe extern "C" fn reovim_shada_hist_iter(
    it: *const c_void,
    kind: u8,
    take: bool,
    out: *mut Entry,
) -> *const c_void {
    // SAFETY: Caller supplies a valid history iterator handle and writable `out`.
    unsafe {
        let mut hist = MaybeUninit::<HistoryEntry>::uninit();
        let next = reovim_edit::input::reovim_hist_iter(it, kind, take, hist.as_mut_ptr().cast());
        // hist_iter only initializes the string pointer at end of iteration.
        out.write(Entry::zeroed());
        let ptr = hist.as_ptr();
        if !(*ptr).string.is_null() {
            let h = hist.assume_init();
            (*out).kind = 4;
            (*out).owned = take;
            (*out).timestamp = h.timestamp;
            (*out).extra = h.additional;
            (*out).data.history = History {
                kind,
                text: h.string,
                separator: if kind == 1 {
                    *h.string.add(h.length + 1)
                } else {
                    0
                },
            };
        }
        next
    }
}
pub(super) unsafe extern "C" fn reovim_shada_hms_insert(
    p: *mut Merger,
    source: *const Entry,
    iterate: bool,
) {
    // SAFETY: Caller supplies a live `Merger` and readable `Entry` with NUL-terminated history text.
    unsafe {
        let e = *source;
        if iterate {
            while (*p).last.kind != 0 && (*p).last.timestamp < e.timestamp {
                reovim_shada_hms_insert(p, &raw const (*p).last, false);
                if (*p).iter.is_null() {
                    (*p).last.kind = 0;
                    break;
                }
                (*p).iter =
                    reovim_shada_hist_iter((*p).iter, (*p).kind, (*p).reading, &raw mut (*p).last);
            }
        }
        let l = &mut (*p).list;
        let key_bytes = CStr::from_ptr(e.data.history.text.cast()).to_bytes();
        if let Some(idx) = l.get_by_text(key_bytes) {
            let existing_ts = l.entry_at(idx).timestamp;
            if e.timestamp > existing_ts {
                let mut evicted = l.remove(idx);
                reovim_shada_free_shada_entry(&raw mut evicted);
            } else {
                if !iterate && e.timestamp == existing_ts {
                    let mut old = l.replace_entry(idx, e);
                    reovim_shada_free_shada_entry(&raw mut old);
                }
                return;
            }
        }
        let after = l.find_insert_after(e.timestamp);
        if let Some(mut evicted) = l.insert_after(after, key_bytes.to_vec(), e) {
            reovim_shada_free_shada_entry(&raw mut evicted);
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_hms_init(
    p: *mut Merger,
    kind: u8,
    size: usize,
    merge: bool,
    reading: bool,
) {
    // SAFETY: Caller supplies a live `Merger` on the main thread.
    unsafe {
        (*p).list.init(size);
        (*p).merging = merge;
        (*p).reading = reading;
        (*p).iter = reovim_shada_hist_iter(ptr::null(), kind, reading, &raw mut (*p).last);
        (*p).kind = kind;
    }
}
pub(super) unsafe extern "C" fn reovim_shada_hms_insert_whole_neovim_history(p: *mut Merger) {
    // SAFETY: Caller supplies an initialized `Merger`.
    unsafe {
        while (*p).last.kind != 0 {
            reovim_shada_hms_insert(p, &raw const (*p).last, false);
            if (*p).iter.is_null() {
                break;
            }
            (*p).iter =
                reovim_shada_hist_iter((*p).iter, (*p).kind, (*p).reading, &raw mut (*p).last);
        }
    }
}
pub(super) unsafe extern "C" fn reovim_shada_hms_to_he_array(
    p: *const Merger,
    out: *mut HistoryEntry,
    idx: *mut i32,
    count: *mut i32,
) {
    // SAFETY: Caller supplies an initialized `Merger` and writable `out`/`idx`/`count`.
    unsafe {
        let mut n = 0;
        for slot_idx in (*p).list.ordered_indices() {
            let e = *(*p).list.entry_at(slot_idx);
            let text = e.data.history.text;
            out.add(n).write(HistoryEntry {
                timestamp: e.timestamp,
                number: n as i32 + 1,
                string: text,
                length: CStr::from_ptr(text.cast()).count_bytes(),
                additional: e.extra,
            });
            n += 1;
        }
        *count = n as i32;
        *idx = n as i32 - 1;
    }
}
pub(super) fn reovim_shada_hms_dealloc(p: &mut Merger) {
    p.list.clear();
}
pub(super) extern "C" fn reovim_shada_hist_type2char(kind: i32) -> i32 {
    i32::from(
        *b":/=@>"
            .get(kind as usize)
            .unwrap_or_else(|| std::process::abort()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_entry(ts: u64) -> Entry {
        let mut e = Entry::zeroed();
        e.kind = 4;
        e.timestamp = ts;
        e
    }

    #[test]
    fn safe_history_list_orders_deduplicates_and_evicts() {
        let mut list = List::default();
        list.init(3);
        assert!(
            list.insert_after(None, b"b".to_vec(), test_entry(20))
                .is_none()
        );
        let after = list.find_insert_after(10);
        assert!(
            list.insert_after(after, b"a".to_vec(), test_entry(10))
                .is_none()
        );
        let after = list.find_insert_after(30);
        assert!(
            list.insert_after(after, b"c".to_vec(), test_entry(30))
                .is_none()
        );

        let ordered: Vec<u64> = list
            .ordered_indices()
            .into_iter()
            .map(|i| list.entry_at(i).timestamp)
            .collect();
        assert_eq!(ordered, vec![10, 20, 30]);
        assert!(list.get_by_text(b"b").is_some());

        // Inserting a 4th item evicts the oldest ("a", ts=10).
        let after = list.find_insert_after(25);
        let evicted = list
            .insert_after(after, b"d".to_vec(), test_entry(25))
            .unwrap();
        assert_eq!(evicted.timestamp, 10);
        assert!(list.get_by_text(b"a").is_none());
        let ordered: Vec<u64> = list
            .ordered_indices()
            .into_iter()
            .map(|i| list.entry_at(i).timestamp)
            .collect();
        assert_eq!(ordered, vec![20, 25, 30]);
    }
}
