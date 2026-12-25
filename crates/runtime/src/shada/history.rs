//! ShaDa entry ownership and bounded, timestamp-ordered history merging.
use super::*;
use crate::value::TypedPayload;
use crate::{
    decoration::ApiDict,
    value::abi_types::HistoryEntry,
    value::{Value, control::clear::tv_clear},
};
use core::{
    hash::{BuildHasherDefault, Hasher},
    mem,
};
use reovim_base::yank_register::{RegisterLine, YankRegister};
use reovim_ui::api::helpers::{api_free_dict, api_free_string};
use std::{collections::HashMap, rc::Rc};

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
#[derive(Clone)]
pub(super) struct History {
    pub kind: u8,
    /// The line of the editor; null for one from a file, which gets its own when the editor takes it.
    pub text: *mut u8,
    /// The text, shared with the list that finds an entry by it.
    pub bytes: Rc<[u8]>,
    pub separator: u8,
}
#[derive(Clone)]
pub(super) enum RegisterLines {
    Owned(Vec<RegisterLine>),
    Borrowed(Rc<YankRegister>),
}

impl RegisterLines {
    pub(super) fn as_slice(&self) -> &[RegisterLine] {
        match self {
            Self::Owned(lines) => lines,
            Self::Borrowed(reg) => reg.lines(),
        }
    }

    pub(super) fn take_owned(&mut self) -> Vec<RegisterLine> {
        match mem::replace(self, Self::Owned(Vec::new())) {
            Self::Owned(lines) => lines,
            Self::Borrowed(reg) => reg.lines().to_vec(),
        }
    }
}

#[derive(Clone)]
pub(super) struct Register {
    pub name: u8,
    pub kind: i32,
    pub lines: RegisterLines,
    pub unnamed: bool,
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
pub(super) struct Buffer {
    pub pos: [i32; 3],
    pub filename: *mut u8,
    pub extra: Native,
}

pub(super) enum EntryData {
    Empty,
    Unknown { kind: u64, bytes: Vec<u8> },
    Header(ApiDict),
    Search(Search),
    Substitution(*mut u8),
    History(History),
    Register(Register),
    Variable(Variable),
    GlobalMark(Mark),
    Jump(Mark),
    Buffers(Vec<Buffer>),
    LocalMark(Mark),
    Change(Mark),
}

impl EntryData {
    pub(super) fn default_for_kind(kind: i32) -> Self {
        match kind {
            0 => Self::Empty,
            1 => Self::Header(ApiDict {
                size: 0,
                capacity: 0,
                items: ptr::null_mut(),
            }),
            2 => Self::Search(Search {
                fields: 0,
                magic: true,
                smartcase: false,
                has_offset: false,
                at_end: false,
                last: true,
                substitute: false,
                highlight: false,
                backward: false,
                offset: 0,
                pattern: ApiString {
                    data: ptr::null_mut(),
                    size: 0,
                },
            }),
            3 => Self::Substitution(ptr::null_mut()),
            4 => Self::History(History {
                kind: 0,
                text: ptr::null_mut(),
                bytes: Rc::default(),
                separator: 0,
            }),
            5 => Self::Register(Register {
                name: 0,
                kind: 0,
                lines: RegisterLines::Owned(Vec::new()),
                unnamed: false,
                width: 0,
            }),
            6 => Self::Variable(Variable {
                name: ptr::null_mut(),
                value: Value::new(TypedPayload::Unknown),
            }),
            7 => Self::GlobalMark(Mark {
                name: b'"',
                position: [1, 0, 0],
                filename: ptr::null_mut(),
            }),
            8 => Self::Jump(Mark {
                name: 0,
                position: [1, 0, 0],
                filename: ptr::null_mut(),
            }),
            9 => Self::Buffers(Vec::new()),
            10 => Self::LocalMark(Mark {
                name: b'"',
                position: [1, 0, 0],
                filename: ptr::null_mut(),
            }),
            11 => Self::Change(Mark {
                name: 0,
                position: [1, 0, 0],
                filename: ptr::null_mut(),
            }),
            _ => std::process::abort(),
        }
    }
}

pub(super) struct Entry {
    pub owned: bool,
    pub timestamp: u64,
    pub data: EntryData,
    pub extra: Native,
}

impl Entry {
    pub(super) const fn empty() -> Self {
        Self {
            owned: false,
            timestamp: 0,
            data: EntryData::Empty,
            extra: ptr::null_mut(),
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        matches!(self.data, EntryData::Empty)
    }

    pub(super) fn kind_u64(&self) -> u64 {
        match &self.data {
            EntryData::Empty => 0,
            EntryData::Unknown { kind, .. } => *kind,
            EntryData::Header(_) => 1,
            EntryData::Search(_) => 2,
            EntryData::Substitution(_) => 3,
            EntryData::History(_) => 4,
            EntryData::Register(_) => 5,
            EntryData::Variable(_) => 6,
            EntryData::GlobalMark(_) => 7,
            EntryData::Jump(_) => 8,
            EntryData::Buffers(_) => 9,
            EntryData::LocalMark(_) => 10,
            EntryData::Change(_) => 11,
        }
    }

    pub(super) fn mark(&self) -> Option<&Mark> {
        match &self.data {
            EntryData::GlobalMark(m)
            | EntryData::Jump(m)
            | EntryData::LocalMark(m)
            | EntryData::Change(m) => Some(m),
            _ => None,
        }
    }

    pub(super) fn disarm(&mut self) {
        self.owned = false;
        self.extra = ptr::null_mut();
    }
}

impl Default for Entry {
    fn default() -> Self {
        Self::empty()
    }
}

impl Drop for Entry {
    fn drop(&mut self) {
        if !self.owned {
            return;
        }
        // SAFETY: When `self.owned` is true, raw pointers inside `self.data` and `self.extra`
        // were allocated via `xmalloc`/API helpers and have not been transferred out.
        unsafe {
            match &mut self.data {
                EntryData::Empty | EntryData::Unknown { .. } => {}
                EntryData::Header(d) => api_free_dict(*d),
                EntryData::Search(s) => api_free_string(s.pattern),
                EntryData::Substitution(p) => xfree(p.cast()),
                EntryData::History(h) => xfree(h.text.cast()),
                EntryData::Register(_) => {}
                EntryData::Variable(v) => {
                    xfree(v.name.cast());
                    tv_clear(&raw mut v.value);
                }
                EntryData::GlobalMark(m)
                | EntryData::Jump(m)
                | EntryData::LocalMark(m)
                | EntryData::Change(m) => xfree(m.filename.cast()),
                EntryData::Buffers(items) => {
                    for b in items.iter() {
                        xfree(b.filename.cast());
                        xfree(b.extra.cast());
                    }
                }
            }
            xfree(self.extra.cast());
        }
    }
}

/// Hashes a history text eight bytes at a time. The default hasher guards against chosen keys,
/// which a user's own history does not need, and costs several times more on a short text.
#[derive(Default)]
struct TextHasher(u64);
impl Hasher for TextHasher {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut word = [0; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            self.write_u64(u64::from_le_bytes(word));
        }
    }
    fn write_u64(&mut self, word: u64) {
        self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, word: usize) {
        self.write_u64(word as u64);
    }
    /// The table takes both ends of the hash; the product is mixed best in its high bits.
    fn finish(&self) -> u64 {
        self.0.rotate_left(26)
    }
}

struct Slot {
    entry: Entry,
    key: Rc<[u8]>,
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
    by_text: HashMap<Rc<[u8]>, usize, BuildHasherDefault<TextHasher>>,
}

impl List {
    pub(super) fn init(&mut self, limit: usize) {
        self.slots.clear();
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
        key: Rc<[u8]>,
        entry: Entry,
    ) -> Option<Entry> {
        if self.slots.is_empty() {
            // Growing in steps would hash every text several times.
            self.by_text.reserve(self.limit.min(1024));
        }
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
            last: Entry::empty(),
            kind: 0,
        }
    }
}
fn reovim_shada_hist_iter(
    it: *const c_void,
    kind: u8,
    take: bool,
    out: &mut Entry,
) -> *const c_void {
    // SAFETY: Caller supplies a valid history iterator handle on the main thread.
    unsafe {
        let mut h = HistoryEntry {
            number: 0,
            string: ptr::null_mut(),
            length: 0,
            timestamp: 0,
            additional: ptr::null_mut(),
        };
        let next = reovim_edit::input::reovim_hist_iter(it, kind, take, (&raw mut h).cast());
        // hist_iter only initializes the string pointer at end of iteration.
        *out = Entry::empty();
        if !h.string.is_null() {
            let bytes = core::slice::from_raw_parts(h.string, h.length).into();
            *out = Entry {
                owned: take,
                timestamp: h.timestamp,
                extra: h.additional,
                data: EntryData::History(History {
                    kind,
                    text: h.string,
                    bytes,
                    separator: if kind == 1 {
                        *h.string.add(h.length + 1)
                    } else {
                        0
                    },
                }),
            };
        }
        next
    }
}
pub(super) fn reovim_shada_hms_insert(p: &mut Merger, entry: Entry, iterate: bool) {
    if iterate {
        while !p.last.is_empty() && p.last.timestamp < entry.timestamp {
            let last = mem::take(&mut p.last);
            reovim_shada_hms_insert(p, last, false);
            if p.iter.is_null() {
                break;
            }
            p.iter = reovim_shada_hist_iter(p.iter, p.kind, p.reading, &mut p.last);
        }
    }
    let EntryData::History(h) = &entry.data else {
        return;
    };
    let key = Rc::clone(&h.bytes);
    let l = &mut p.list;
    if let Some(idx) = l.get_by_text(&key) {
        let existing_ts = l.entry_at(idx).timestamp;
        if entry.timestamp > existing_ts {
            l.remove(idx);
        } else {
            if !iterate && entry.timestamp == existing_ts {
                l.replace_entry(idx, entry);
            }
            return;
        }
    }
    let after = l.find_insert_after(entry.timestamp);
    l.insert_after(after, key, entry);
}
pub(super) fn reovim_shada_hms_init(
    p: &mut Merger,
    kind: u8,
    size: usize,
    merge: bool,
    reading: bool,
) {
    p.list.init(size);
    p.merging = merge;
    p.reading = reading;
    p.iter = reovim_shada_hist_iter(ptr::null(), kind, reading, &mut p.last);
    p.kind = kind;
}
pub(super) fn reovim_shada_hms_insert_whole_neovim_history(p: &mut Merger) {
    while !p.last.is_empty() {
        let last = mem::take(&mut p.last);
        reovim_shada_hms_insert(p, last, false);
        if p.iter.is_null() {
            break;
        }
        p.iter = reovim_shada_hist_iter(p.iter, p.kind, p.reading, &mut p.last);
    }
}
pub(super) fn reovim_shada_hms_to_he_array(p: &mut Merger, out: &mut [HistoryEntry]) -> (i32, i32) {
    let mut n = 0;
    for slot_idx in p.list.ordered_indices() {
        let e = p.list.entry_mut(slot_idx);
        let EntryData::History(ref h) = e.data else {
            continue;
        };
        let text = if h.text.is_null() {
            super::parse::dupz_with_sep(&h.bytes, h.separator)
        } else {
            h.text
        };
        let length = h.bytes.len();
        let extra = e.extra;
        let timestamp = e.timestamp;
        e.disarm();
        out[n] = HistoryEntry {
            timestamp,
            number: n as i32 + 1,
            string: text,
            length,
            additional: extra,
        };
        n += 1;
    }
    (n as i32 - 1, n as i32)
}
pub(super) fn reovim_shada_hms_dealloc(p: &mut Merger) {
    p.list.clear();
}
pub(super) fn reovim_shada_hist_type2char(kind: i32) -> i32 {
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
        Entry {
            owned: false,
            timestamp: ts,
            data: EntryData::default_for_kind(4),
            extra: ptr::null_mut(),
        }
    }

    #[test]
    fn entry_data_default_for_kind_and_kind_u64() {
        assert!(Entry::empty().is_empty());
        assert_eq!(Entry::empty().kind_u64(), 0);
        for k in 1..=11 {
            let e = Entry {
                owned: false,
                timestamp: 42,
                data: EntryData::default_for_kind(k),
                extra: ptr::null_mut(),
            };
            assert!(!e.is_empty());
            assert_eq!(e.kind_u64(), k as u64);
        }
        let u = Entry {
            owned: true,
            timestamp: 99,
            data: EntryData::Unknown {
                kind: 999,
                bytes: vec![1, 2, 3],
            },
            extra: ptr::null_mut(),
        };
        assert_eq!(u.kind_u64(), 999);
    }

    #[test]
    fn safe_history_list_orders_deduplicates_and_evicts() {
        let mut list = List::default();
        list.init(3);
        assert!(
            list.insert_after(None, b"b"[..].into(), test_entry(20))
                .is_none()
        );
        let after = list.find_insert_after(10);
        assert!(
            list.insert_after(after, b"a"[..].into(), test_entry(10))
                .is_none()
        );
        let after = list.find_insert_after(30);
        assert!(
            list.insert_after(after, b"c"[..].into(), test_entry(30))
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
            .insert_after(after, b"d"[..].into(), test_entry(25))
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
