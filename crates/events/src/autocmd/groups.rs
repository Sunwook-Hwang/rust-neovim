//! Group identity maps and command/query parsing share the registry owner.
use super::{parse_event, registry, white};
use core::{
    ffi::{CStr, c_void},
    ptr,
    sync::atomic::{AtomicBool, AtomicI32, Ordering},
};
use reovim_base::expand::{self, Expand, TakeName};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const ERROR: i32 = -2;
const ALL: i32 = -3;
const DELETED: i32 = -4;
pub(super) const AUGROUP_DEFAULT: i32 = -1;

/// Owned, insertion-ordered augroup name/id registry replacing the C `Map(String, int)` and
/// `Map(int, String)` tables.
///
/// Each active entry in `id_to_name` owns an independent NUL-terminated `Box<[u8]>` whose heap
/// address remains stable for as long as the id stays in the map, matching the C pointer lifetime
/// expected by `augroup_name(id)` callers.
pub(crate) struct AugroupRegistry {
    next_id: i32,
    /// Insertion-ordered `(nul_terminated_name, id_or_deleted)` pairs for `:augroup` listing.
    entries: Vec<(Box<[u8]>, i32)>,
    /// Index into `entries` keyed by raw name bytes (without trailing NUL).
    name_index: HashMap<Box<[u8]>, usize>,
    /// Active group id (`> 0`) -> NUL-terminated heap buffer with stable address.
    id_to_name: HashMap<i32, Box<[u8]>>,
}

fn to_nul_box(bytes: &[u8]) -> Box<[u8]> {
    let mut v = Vec::with_capacity(bytes.len() + 1);
    v.extend_from_slice(bytes);
    v.push(0);
    v.into_boxed_slice()
}

impl AugroupRegistry {
    pub(crate) fn new() -> Self {
        Self {
            next_id: 1,
            entries: Vec::new(),
            name_index: HashMap::new(),
            id_to_name: HashMap::new(),
        }
    }

    pub(crate) fn next_id(&self) -> i32 {
        self.next_id
    }

    pub(crate) fn find(&self, name: &[u8]) -> i32 {
        self.name_index
            .get(name)
            .map(|&idx| self.entries[idx].1)
            .filter(|&v| v == DELETED || v > 0)
            .unwrap_or(ERROR)
    }

    pub(crate) fn add(&mut self, name: &[u8]) -> i32 {
        debug_assert!(!name.eq_ignore_ascii_case(b"end"));
        let old = self.find(name);
        if old > 0 {
            return old;
        }
        if old == DELETED {
            self.map_delete(old, Some(name));
        }
        let id = self.next_id;
        self.next_id += 1;
        let idx = self.entries.len();
        self.entries.push((to_nul_box(name), id));
        self.name_index.insert(name.into(), idx);
        self.id_to_name.insert(id, to_nul_box(name));
        id
    }

    pub(crate) fn mark_legacy_deleted(&mut self, id: i32, name: &[u8]) {
        if let Some(&idx) = self.name_index.get(name) {
            self.entries[idx].1 = DELETED;
        } else {
            let idx = self.entries.len();
            self.entries.push((to_nul_box(name), DELETED));
            self.name_index.insert(name.into(), idx);
        }
        if id > 0 {
            self.id_to_name.remove(&id);
        }
    }

    pub(crate) fn map_delete(&mut self, id: i32, name: Option<&[u8]>) {
        if let Some(name) = name
            && let Some(idx) = self.name_index.remove(name)
        {
            self.entries.swap_remove(idx);
            if idx < self.entries.len() {
                let swapped_nul = &self.entries[idx].0;
                let swapped_key = &swapped_nul[..swapped_nul.len().saturating_sub(1)];
                if let Some(slot) = self.name_index.get_mut(swapped_key) {
                    *slot = idx;
                }
            }
        }
        if id > 0 {
            self.id_to_name.remove(&id);
        }
    }

    /// What `augroup_name()` gives: `None` for a number that no group had.
    pub(crate) fn name_text(&self, mut group: i32, current: i32) -> Option<&CStr> {
        debug_assert!(group != 0);
        if group == DELETED {
            return Some(DELETED_NAME);
        }
        if group == ALL {
            group = current;
        }
        if group == self.next_id {
            return Some(c"END");
        }
        if group > self.next_id {
            return None;
        }
        let name = self.id_to_name.get(&group);
        Some(name.map_or(DELETED_NAME, |name| {
            CStr::from_bytes_until_nul(name).unwrap_or_default()
        }))
    }

    pub(crate) fn list_display_names(&self) -> Vec<Box<[u8]>> {
        self.entries
            .iter()
            .map(|(nul_name, value)| {
                if *value > 0 {
                    nul_name.clone()
                } else {
                    to_nul_box(b"--Deleted--")
                }
            })
            .collect()
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.name_index.clear();
        self.id_to_name.clear();
    }
}

static REGISTRY: LazyLock<Mutex<AugroupRegistry>> =
    LazyLock::new(|| Mutex::new(AugroupRegistry::new()));
static CURRENT_AUGROUP: AtomicI32 = AtomicI32::new(AUGROUP_DEFAULT);
static INCLUDE_GROUPS: AtomicBool = AtomicBool::new(false);

#[inline]
pub(crate) fn current_group() -> i32 {
    CURRENT_AUGROUP.load(Ordering::Relaxed)
}

#[inline]
pub(crate) fn set_current_group(id: i32) {
    CURRENT_AUGROUP.store(id, Ordering::Relaxed);
}

#[inline]
pub(crate) fn include_groups() -> bool {
    INCLUDE_GROUPS.load(Ordering::Relaxed)
}

#[inline]
pub(crate) fn set_include_groups(val: bool) {
    INCLUDE_GROUPS.store(val, Ordering::Relaxed);
}

pub(crate) fn list_display_names() -> Vec<Box<[u8]>> {
    REGISTRY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .list_display_names()
}

pub(crate) fn clear_all() {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Pure Safe Rust result of parsing an `exists('#group#event#pattern')` query.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExistsQuery<'a> {
    GroupOnlyExists,
    UnknownEvent,
    Match {
        group: i32,
        event: i32,
        pattern: Option<&'a [u8]>,
        is_buffer_local: bool,
    },
}

/// Pure Safe Rust parser for `exists('#...')` autocmd queries.
pub(crate) fn parse_exists_query<'a>(
    input: &'a [u8],
    lookup_group: impl FnOnce(&[u8]) -> i32,
) -> ExistsQuery<'a> {
    let (first, rest1) = match split_hash_offset(input) {
        Some(off) => (&input[..off], Some(&input[off + 1..])),
        None => (input, None),
    };
    let mut group = lookup_group(first);
    let (event_name, pattern) = if group == ERROR {
        group = ALL;
        (first, rest1)
    } else {
        let Some(after_group) = rest1 else {
            return ExistsQuery::GroupOnlyExists;
        };
        match split_hash_offset(after_group) {
            Some(off) => (&after_group[..off], Some(&after_group[off + 1..])),
            None => (after_group, None),
        }
    };
    let event = parse_event(event_name).0;
    if event == super::COUNT {
        return ExistsQuery::UnknownEvent;
    }
    let is_buffer_local = pattern.is_some_and(|p| p.eq_ignore_ascii_case(b"<buffer>"));
    ExistsQuery::Match {
        group,
        event,
        pattern,
        is_buffer_local,
    }
}

/// Pure Safe Rust scanner for a leading augroup name token (stopped by whitespace or `|`).
/// Returns `(token_len, next_offset_after_whitespace)`.
pub(crate) fn scan_group_token(input: &[u8]) -> (usize, usize) {
    let token_len = input
        .iter()
        .position(|&b| white(b) || b == b'|')
        .unwrap_or(input.len());
    let mut next = token_len;
    while next < input.len() && white(input[next]) {
        next += 1;
    }
    (token_len, next)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EventScanError {
    WildcardTrailing,
    UnknownEvent(usize),
}

/// Pure Safe Rust validator/scanner for the event list in `:autocmd` / `:doautocmd`.
/// Returns `Ok(end_offset)` on success, or `Err(EventScanError)` on invalid wildcard or unknown event.
pub(crate) fn scan_event_list(input: &[u8]) -> Result<usize, EventScanError> {
    if input.first() == Some(&b'*') {
        if let Some(&next) = input.get(1)
            && !white(next)
        {
            return Err(EventScanError::WildcardTrailing);
        }
        return Ok(1);
    }
    let mut pos = 0;
    while pos < input.len() && input[pos] != b'|' && !white(input[pos]) {
        let (event, adv) = parse_event(&input[pos..]);
        if event >= super::COUNT {
            return Err(EventScanError::UnknownEvent(pos));
        }
        pos += adv;
    }
    Ok(pos)
}

/// Pure Safe Rust lookup of the first `#` separator in an `exists('#group#event#pat')` query.
#[inline]
pub(crate) fn split_hash_offset(input: &[u8]) -> Option<usize> {
    input.iter().position(|&b| b == b'#')
}

/// Pure Safe Rust lookup of the `index`-th event name (optionally restricted to window-local events).
pub(crate) fn event_entry_by_index(index: i32, window_only: bool) -> Option<usize> {
    if !(0..super::COUNT).contains(&index) {
        return None;
    }
    if !window_only {
        return Some(index as usize);
    }
    let mut j = 0i32;
    for i in 0..super::COUNT as usize {
        j += i32::from(super::retired::EVENT_NAMES[i].event <= 0);
        if j == index + 1 {
            return Some(i);
        }
    }
    None
}
/// What a list shows for a group that is gone. A static: `reovim_autocmd_expand_event` knows it by its
/// address.
pub(super) static DELETED_NAME: &CStr = c"--Deleted--";

/// Calls `show` with the name of `group`, see [`AugroupRegistry::name_text`].
fn with_name<R>(group: i32, show: impl FnOnce(Option<&CStr>) -> R) -> R {
    let current = current_group();
    let groups = REGISTRY.lock().unwrap_or_else(|e| e.into_inner());
    show(groups.name_text(group, current))
}

fn name_address(name: Option<&CStr>) -> *mut u8 {
    name.map_or(ptr::null_mut(), |name| name.as_ptr().cast_mut().cast())
}

/// The address of the name of `group` for a C caller, good until the group is deleted.
fn name(group: i32) -> *mut u8 {
    with_name(group, name_address)
}

pub(crate) fn find_bytes(name: &[u8]) -> i32 {
    REGISTRY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .find(name)
}

pub(crate) fn add_bytes(name: &[u8]) -> i32 {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).add(name)
}

fn map_delete_bytes(id: i32, name: Option<&[u8]>) {
    REGISTRY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .map_delete(id, name);
}

/// The name that a list shows for `group`: `--Deleted--` for one that is gone, `None` for a number
/// that no group had.
pub(crate) fn shown_name(group: i32) -> Option<std::ffi::CString> {
    with_name(group, |name| name.map(CStr::to_owned))
}

pub fn reovim_autocmd_group_name(group: i32, _h: *const c_void) -> *mut u8 {
    name(group)
}

pub fn group_exists(name: &CStr) -> bool {
    find_bytes(name.to_bytes()) > 0
}

pub(crate) fn delete_group(name: Option<&CStr>, legacy: bool) {
    let bytes = name.map_or(&[][..], CStr::to_bytes);
    let group = find_bytes(bytes);
    if group == ERROR {
        super::retired::reovim_autocmd_group_message(0, name);
        return;
    }
    if group == current_group() {
        super::retired::reovim_autocmd_group_message(1, None);
        return;
    }
    for event in 0..crate::autocmd::registry::COUNT {
        if !legacy {
            registry::delete_matching(event, |pat| pat.group == group, || {});
        } else if registry::any_live_pattern(event, |pat| pat.group == group) {
            super::retired::reovim_autocmd_group_message(2, None);
            REGISTRY
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .mark_legacy_deleted(group, bytes);
            return;
        }
    }
    map_delete_bytes(group, name.map(CStr::to_bytes));
    registry::cleanup();
}

/// Parses an optional leading augroup name from `input`.
/// Returns `(group_id, bytes_consumed)` where `group_id` is `ALL` (`-3`) if no valid group matched.
pub(super) fn parse_argument_group(input: &[u8]) -> (i32, usize) {
    let (token_len, next_off) = scan_group_token(input);
    if token_len == 0 {
        return (ALL, 0);
    }
    let group = find_bytes(&input[..token_len]);
    if group != ERROR {
        (group, next_off)
    } else {
        (ALL, 0)
    }
}

/// Validates and skips the event list prefix of `input`.
/// Returns `Some(end_offset)` on success, or emits the Neovim error message and returns `None`.
pub(super) fn skip_event_list(input: &CStr, have_group: bool) -> Option<usize> {
    let bytes = input.to_bytes();
    match scan_event_list(bytes) {
        Ok(end_off) => Some(end_off),
        Err(EventScanError::WildcardTrailing) => {
            super::retired::reovim_autocmd_group_message(3, Some(input));
            None
        }
        Err(EventScanError::UnknownEvent(off)) => {
            let tail = CStr::from_bytes_with_nul(&input.to_bytes_with_nul()[off..]).ok();
            super::retired::reovim_autocmd_group_message(if have_group { 4 } else { 5 }, tail);
            None
        }
    }
}

/// Whether there is an autocommand for `query`, the argument of `exists('#...')`.
pub(crate) fn exists(query: &CStr) -> bool {
    let bytes = query.to_bytes();
    let (group, event, pattern, is_buffer_local) = match parse_exists_query(bytes, find_bytes) {
        ExistsQuery::GroupOnlyExists => return true,
        ExistsQuery::UnknownEvent => return false,
        ExistsQuery::Match {
            group,
            event,
            pattern,
            is_buffer_local,
        } => (group, event, pattern, is_buffer_local),
    };
    let pattern = pattern.filter(|_| !is_buffer_local);
    let target_buf = if is_buffer_local {
        match reovim_base::live_state::current_buffer() {
            Some(buf) => Some(buf.number()),
            None => return false,
        }
    } else {
        None
    };
    registry::any_live_pattern(event, |pat| {
        (group == ALL || pat.group == group)
            && match (pattern, target_buf) {
                (None, None) => true,
                (_, Some(buf_num)) => pat.scope.is_of_buffer(buf_num),
                (Some(name), None) => {
                    crate::paths::native::compare_names(pat.text.as_bytes(), name) == 0
                }
            }
    })
}

/// The names of the groups, for the completion.
pub fn reovim_autocmd_expand_group(_xp: &Expand, index: i32, take: &mut TakeName<'_>) -> bool {
    with_name(index + 1, |name| expand::give(name, take))
}

/// The names of the groups, when they are wanted, and then of the events, for the completion.
pub fn reovim_autocmd_expand_event(_xp: &Expand, index: i32, take: &mut TakeName<'_>) -> bool {
    let given = with_name(index + 1, |name| {
        let hidden =
            |name: &CStr| !include_groups() || core::ptr::eq(name.as_ptr(), DELETED_NAME.as_ptr());
        expand::give(name.map(|name| if hidden(name) { c"" } else { name }), take)
    });
    if given {
        return true;
    }
    let next = REGISTRY.lock().unwrap_or_else(|e| e.into_inner()).next_id();
    let i = index - next;
    let name = usize::try_from(i)
        .ok()
        .and_then(|i| super::retired::EVENT_NAME_TEXT.get(i).copied());
    expand::give(name, take)
}

pub fn reovim_autocmd_event_no_group(index: i32, window: bool) -> Option<&'static core::ffi::CStr> {
    event_entry_by_index(index, window).map(|event| super::retired::EVENT_NAME_TEXT[event])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_group_token_boundaries() {
        assert_eq!(scan_group_token(b"MyGroup   BufRead"), (7, 10));
        assert_eq!(scan_group_token(b"MyGroup|echo"), (7, 7));
        assert_eq!(scan_group_token(b"MyGroup"), (7, 7));
        assert_eq!(scan_group_token(b"  leading"), (0, 2));
        assert_eq!(scan_group_token(b""), (0, 0));
    }

    #[test]
    fn scan_event_list_valid_and_errors() {
        assert_eq!(scan_event_list(b"*"), Ok(1));
        assert_eq!(scan_event_list(b"* *.rs"), Ok(1));
        assert_eq!(
            scan_event_list(b"*foo"),
            Err(EventScanError::WildcardTrailing)
        );
        assert_eq!(scan_event_list(b"BufRead,BufWrite *.rs"), Ok(16));
        assert_eq!(scan_event_list(b"BufRead|echo"), Ok(7));
        assert_eq!(
            scan_event_list(b"BufRead,Bogus *.rs"),
            Err(EventScanError::UnknownEvent(8))
        );
        assert_eq!(scan_event_list(b""), Ok(0));
    }

    #[test]
    fn split_hash_offset_cases() {
        assert_eq!(split_hash_offset(b"MyGroup#BufRead#*.rs"), Some(7));
        assert_eq!(split_hash_offset(b"#leading"), Some(0));
        assert_eq!(split_hash_offset(b"nohash"), None);
        assert_eq!(split_hash_offset(b""), None);
    }

    #[test]
    fn event_entry_by_index_bounds_and_window_filter() {
        assert_eq!(event_entry_by_index(-1, false), None);
        assert_eq!(event_entry_by_index(super::super::COUNT, false), None);
        assert_eq!(event_entry_by_index(0, false), Some(0));

        // Window-only filter must only return entries with `event <= 0`
        if let Some(idx) = event_entry_by_index(0, true) {
            assert!(super::super::retired::EVENT_NAMES[idx].event <= 0);
        }
        assert_eq!(event_entry_by_index(super::super::COUNT, true), None);
    }

    #[test]
    fn augroup_registry_lifecycle_and_dedup() {
        let mut reg = AugroupRegistry::new();
        assert_eq!(reg.next_id(), 1);
        assert_eq!(reg.find(b"Alpha"), ERROR);

        let a = reg.add(b"Alpha");
        let b = reg.add(b"Beta");
        let c = reg.add(b"Gamma");
        assert_eq!((a, b, c), (1, 2, 3));
        assert_eq!(reg.add(b"Alpha"), a);
        assert_eq!(reg.find(b"Beta"), b);
        assert_eq!(reg.next_id(), 4);

        // Listing preserves insertion order and NUL termination.
        let names = reg.list_display_names();
        assert_eq!(
            names.iter().map(|n| n.as_ref()).collect::<Vec<_>>(),
            vec![b"Alpha\0".as_slice(), b"Beta\0", b"Gamma\0"]
        );

        // Legacy delete marks name as DELETED, drops id_to_name, and displays `--Deleted--`.
        reg.mark_legacy_deleted(b, b"Beta");
        assert_eq!(reg.find(b"Beta"), DELETED);
        assert_eq!(reg.name_text(b, AUGROUP_DEFAULT), Some(DELETED_NAME));
        let names_after_legacy = reg.list_display_names();
        assert_eq!(
            names_after_legacy
                .iter()
                .map(|n| n.as_ref())
                .collect::<Vec<_>>(),
            vec![b"Alpha\0".as_slice(), b"--Deleted--\0", b"Gamma\0"]
        );

        // Re-adding a legacy-deleted group allocates a fresh id.
        let b2 = reg.add(b"Beta");
        assert_eq!(b2, 4);
        assert_eq!(reg.find(b"Beta"), 4);

        // Full delete of middle entry updates swapped element's index cleanly.
        reg.map_delete(a, Some(b"Alpha"));
        assert_eq!(reg.find(b"Alpha"), ERROR);
        assert_eq!(reg.find(b"Gamma"), c);
        assert_eq!(reg.find(b"Beta"), b2);

        // END / out-of-range sentinel behavior.
        assert!(reg.name_text(reg.next_id(), AUGROUP_DEFAULT).is_some());
        assert!(reg.name_text(reg.next_id() + 1, AUGROUP_DEFAULT).is_none());

        // Clear drops all entries while keeping next_id monotonic.
        reg.clear();
        assert_eq!(reg.find(b"Gamma"), ERROR);
        assert_eq!(reg.list_display_names().len(), 0);
        assert_eq!(reg.next_id(), 5);
    }

    #[test]
    fn parse_exists_query_variants() {
        let lookup = |name: &[u8]| if name == b"MyGroup" { 7 } else { ERROR };
        assert_eq!(
            parse_exists_query(b"MyGroup", lookup),
            ExistsQuery::GroupOnlyExists
        );
        assert_eq!(
            parse_exists_query(b"MyGroup#BogusEvent", lookup),
            ExistsQuery::UnknownEvent
        );
        let buf_read = parse_event(b"BufRead").0;
        assert_eq!(
            parse_exists_query(b"MyGroup#BufRead#*.rs", lookup),
            ExistsQuery::Match {
                group: 7,
                event: buf_read,
                pattern: Some(b"*.rs"),
                is_buffer_local: false,
            }
        );
        assert_eq!(
            parse_exists_query(b"BufRead#<BUFFER>", lookup),
            ExistsQuery::Match {
                group: ALL,
                event: buf_read,
                pattern: Some(b"<BUFFER>"),
                is_buffer_local: true,
            }
        );
        assert_eq!(
            parse_exists_query(b"BufRead", lookup),
            ExistsQuery::Match {
                group: ALL,
                event: buf_read,
                pattern: None,
                is_buffer_local: false,
            }
        );
    }
}
