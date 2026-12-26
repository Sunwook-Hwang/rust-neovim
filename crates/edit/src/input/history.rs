//! The histories of the command line, searches, expressions, input() and debug mode.
//!
//! A history is a ring of 'history' places. A place is named by its index, which the command line
//! keeps while the user walks through the lines, so a line stays at its index until a newer line
//! takes the place. Lines are shared: who walks a history holds the line, not the ring, because a
//! message or a mapping in between can run code that changes the history.
use super::*;
use crate::value::{Value, ValueRef};
use reovim_base::expand::Expand;
use std::ffi::CString;
use std::rc::Rc;

/// Names of the histories, used by `:history` and the `hist*()` functions.
const NAMES: [&CStr; 5] = [c"cmd", c"search", c"expr", c"input", c"debug"];

/// Command-line history kind corresponding to Vim's five history rings.
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HistoryKind {
    Cmd = 0,
    Search = 1,
    Expr = 2,
    Input = 3,
    Debug = 4,
}

impl HistoryKind {
    const ALL: [Self; 5] = [
        Self::Cmd,
        Self::Search,
        Self::Expr,
        Self::Input,
        Self::Debug,
    ];

    const NAMES: [&'static [u8]; 5] = [b"cmd", b"search", b"expr", b"input", b"debug"];

    #[inline]
    const fn index(self) -> usize {
        self as usize
    }

    #[inline]
    const fn as_i32(self) -> i32 {
        self as i32
    }

    #[inline]
    const fn is_search(self) -> bool {
        matches!(self, Self::Search)
    }

    #[inline]
    const fn from_i32(kind: i32) -> Option<Self> {
        match kind {
            0 => Some(Self::Cmd),
            1 => Some(Self::Search),
            2 => Some(Self::Expr),
            3 => Some(Self::Input),
            4 => Some(Self::Debug),
            _ => None,
        }
    }

    #[inline]
    const fn from_u8(kind: u8) -> Option<Self> {
        Self::from_i32(kind as i32)
    }

    #[inline]
    const fn from_char(character: i32) -> Option<Self> {
        match character {
            58 => Some(Self::Cmd),
            0 | 47 | 63 => Some(Self::Search),
            61 => Some(Self::Expr),
            64 => Some(Self::Input),
            62 => Some(Self::Debug),
            _ => None,
        }
    }

    fn parse_bytes(name: &[u8]) -> Option<Self> {
        if name.is_empty() {
            return None;
        }
        for (&kind, full) in Self::ALL.iter().zip(Self::NAMES.iter()) {
            if name.len() <= full.len() && full[..name.len()].eq_ignore_ascii_case(name) {
                return Some(kind);
            }
        }
        if name.len() == 1 && b":=@>?/".contains(&name[0]) {
            Self::from_char(i32::from(name[0] as i8))
        } else {
            None
        }
    }

    #[inline]
    fn name(self) -> Option<&'static CStr> {
        Some(NAMES[self.index()])
    }
}

fn history_type(character: i32) -> i32 {
    HistoryKind::from_char(character).map_or(-1, HistoryKind::as_i32)
}

/// Pure Safe Rust parser for Vim history type names (`cmd`, `search`, `expr`, `input`,
/// `debug`, or unique prefixes) and single-character shorthands (`:`, `=`, `@`, `>`, `?`, `/`).
pub(crate) fn parse_history_kind_bytes(name: &[u8]) -> i32 {
    HistoryKind::parse_bytes(name).map_or(-1, HistoryKind::as_i32)
}

fn history_kind(name: &[u8], return_default: bool) -> i32 {
    if name.is_empty() {
        return if return_default {
            -2
        } else {
            history_type(first_character())
        };
    }
    parse_history_kind_bytes(name)
}

#[derive(Debug, PartialEq, Eq)]
struct HistoryResizePlan {
    older: usize,
    recent: usize,
    start_older: usize,
    start_recent: usize,
    new_newest: i32,
}

fn compute_history_resize_plan(old_len: usize, new_len: usize, newest: i32) -> HistoryResizePlan {
    if newest < 0 {
        return HistoryResizePlan {
            older: 0,
            recent: 0,
            start_older: 0,
            start_recent: 0,
            new_newest: -1,
        };
    }
    let newest_count = (newest as usize) + 1;
    let recent = newest_count.min(new_len);
    let copied = new_len.min(old_len);
    let older = copied - recent;
    let start_recent = newest_count - recent;
    let start_older = old_len - older;
    HistoryResizePlan {
        older,
        recent,
        start_older,
        start_recent,
        new_newest: (copied as i32) - 1,
    }
}

/// Fields of a ShaDa entry that this editor does not know: they are written back as they were read.
#[derive(Debug)]
pub struct UnknownFields {
    pub count: u32,
    pub bytes: Box<[u8]>,
}

/// One line of a history.
#[derive(Clone, Debug)]
pub struct HistoryLine {
    pub number: i32,
    pub text: Rc<CStr>,
    /// The character that started a search; NUL in the other histories.
    pub separator: u8,
    pub timestamp: u64,
    pub unknown: Option<Rc<UnknownFields>>,
}

struct Ring {
    /// The places used so far; those from here to 'history' are empty.
    places: Vec<Option<HistoryLine>>,
    /// The value of 'history'.
    length: usize,
    /// The place of the newest line, `None` before the first one. The place is empty after its line
    /// was deleted and no other is left.
    newest: Option<usize>,
    /// The number of the newest line.
    number: i32,
    /// Hashes of the lines: a hash that is not here proves that the line is new, so that adding it
    /// needs no walk through the ring. Hashes of deleted lines stay, they only cost a walk. `None`
    /// when not known.
    hashes: Option<HashSet<u64, BuildHasherDefault<KeyHasher>>>,
}

impl Ring {
    const fn new() -> Self {
        Self {
            places: Vec::new(),
            length: 0,
            newest: None,
            number: 0,
            hashes: None,
        }
    }

    fn line(&self, index: usize) -> Option<&HistoryLine> {
        self.places.get(index)?.as_ref()
    }

    /// The number of the line at `index`, zero for an empty place.
    fn number_at(&self, index: usize) -> i32 {
        self.line(index).map_or(0, |line| line.number)
    }

    fn take(&mut self, index: usize) -> Option<HistoryLine> {
        self.places.get_mut(index)?.take()
    }

    fn put(&mut self, index: usize, line: Option<HistoryLine>) {
        if index >= self.places.len() {
            if line.is_none() {
                return;
            }
            self.places.resize_with(index + 1, || None);
        }
        self.places[index] = line;
    }

    /// Moves the lines after `index` up to the newest one a place back, over the one at `index`.
    fn close_gap(&mut self, mut index: usize, newest: usize) {
        while index != newest {
            let next = ring_next(index, self.length);
            let line = self.take(next);
            self.put(index, line);
            index = next;
        }
    }

    fn resize(&mut self, length: usize) {
        let plan = compute_history_resize_plan(
            self.length,
            length,
            self.newest.map_or(-1, |newest| newest as i32),
        );
        let mut places = Vec::with_capacity(plan.older + plan.recent);
        places.extend((plan.start_older..plan.start_older + plan.older).map(|i| self.take(i)));
        places.extend((plan.start_recent..plan.start_recent + plan.recent).map(|i| self.take(i)));
        self.places = places;
        self.newest = usize::try_from(plan.new_newest).ok();
        self.length = length;
    }

    fn may_contain(&mut self, key: u64, searches: bool) -> bool {
        // Hashes of old lines pile up: past twice the length of the ring they are made again.
        if self
            .hashes
            .as_ref()
            .is_some_and(|hashes| hashes.len() > 2 * self.length)
        {
            self.hashes = None;
        }
        let places = &self.places;
        self.hashes
            .get_or_insert_with(|| {
                let lines = places.iter().flatten();
                lines
                    .map(|line| line_hash(line.text.to_bytes(), line.separator, searches))
                    .collect()
            })
            .contains(&key)
    }

    /// Makes the line `text` the newest one when the ring has it.
    fn renew(&mut self, key: u64, text: &[u8], separator: u8, searches: bool) -> bool {
        let Some(newest) = self.newest else {
            return false;
        };
        if !self.may_contain(key, searches) {
            return false;
        }
        let mut index = newest;
        loop {
            let Some(line) = self.line(index) else {
                return false;
            };
            if line.text.to_bytes() == text && (!searches || line.separator == separator) {
                break;
            }
            index = ring_prev(index, self.length);
            if index == newest {
                return false;
            }
        }
        let Some(mut line) = self.take(index) else {
            return false;
        };
        self.close_gap(index, newest);
        self.number += 1;
        line.number = self.number;
        line.timestamp = os_time_now();
        line.unknown = None;
        self.put(newest, Some(line));
        true
    }

    /// Adds a line whose [`line_hash`] is `key`.
    fn append(&mut self, key: u64, text: Rc<CStr>, separator: u8) {
        let index = self
            .newest
            .map_or(0, |newest| ring_next(newest, self.length));
        if let Some(hashes) = &mut self.hashes {
            hashes.insert(key);
        }
        self.newest = Some(index);
        self.number += 1;
        let line = HistoryLine {
            number: self.number,
            text,
            separator,
            timestamp: os_time_now(),
            unknown: None,
        };
        self.put(index, Some(line));
    }

    /// The place of line `number`; below zero it counts back from the newest one.
    fn find(&self, number: i32) -> Option<usize> {
        let newest = self.newest?;
        if number == 0 {
            return None;
        }
        let index = if number > 0 {
            let mut index = newest;
            while self.number_at(index) > number {
                index = ring_prev(index, self.length);
                if index == newest {
                    return None;
                }
            }
            (self.number_at(index) == number).then_some(index)?
        } else {
            self.back(newest, number)?
        };
        self.line(index).map(|_| index)
    }

    /// The place that is number `number` (below zero) counted back from the newest one.
    fn back(&self, newest: usize, number: i32) -> Option<usize> {
        let back = number.unsigned_abs() as usize;
        (back <= self.length).then(|| (newest + self.length + 1 - back) % self.length)
    }

    /// The line number that `bound` of `:history` stands for.
    fn resolve_bound(&self, newest: usize, bound: i32) -> i32 {
        if bound >= 0 {
            return bound;
        }
        self.back(newest, bound)
            .map_or(0, |index| self.number_at(index))
    }

    fn delete(&mut self, index: usize, newest: usize) {
        self.put(index, None);
        self.close_gap(index, newest);
        self.newest = Some(ring_prev(newest, self.length));
    }

    /// Deletes the lines that `matched` holds a true for, counted back from the newest one.
    fn delete_matched(&mut self, matched: &[bool]) {
        let Some(newest) = self.newest else {
            return;
        };
        let mut index = newest;
        let mut last = newest;
        for &matched in matched {
            let line = self.take(index);
            if !matched {
                self.put(last, line);
                last = ring_prev(last, self.length);
            }
            index = ring_prev(index, self.length);
        }
        if self.line(newest).is_none() {
            self.newest = None;
        }
    }
}

struct Histories {
    rings: [Ring; 5],
    /// `maptick` when a mapping added the last search: only the last search of one is kept.
    last_mapping_tick: i32,
}

thread_local! {
    static HISTORIES: RefCell<Histories> = const { RefCell::new(Histories {
        rings: [const { Ring::new() }; 5],
        last_mapping_tick: -1,
    }) };
}

fn with_ring<R>(kind: HistoryKind, f: impl FnOnce(&mut Ring) -> R) -> R {
    HISTORIES.with_borrow_mut(|histories| f(&mut histories.rings[kind.index()]))
}

/// The keys of the set are hashes already.
#[derive(Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }

    fn write_u64(&mut self, key: u64) {
        self.0 = key;
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

fn line_hash(text: &[u8], separator: u8, searches: bool) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    if searches {
        separator.hash(&mut hasher);
    }
    hasher.finish()
}

#[inline]
const fn ring_next(index: usize, len: usize) -> usize {
    let next = index + 1;
    if next >= len { 0 } else { next }
}

#[inline]
const fn ring_prev(index: usize, len: usize) -> usize {
    if index == 0 { len - 1 } else { index - 1 }
}

/// The number of places of each history: the value of 'history' when it was last looked at.
pub fn length() -> usize {
    HISTORIES.with_borrow(|histories| histories.rings[0].length)
}

/// Gives the histories the length that 'history' has now.
pub fn init() {
    let new_length = reovim_base::option_values::HISTORY.get().max(0) as usize;
    HISTORIES.with_borrow_mut(|histories| {
        for ring in &mut histories.rings {
            if ring.length != new_length {
                ring.resize(new_length);
            }
        }
    });
}

/// The index of the newest line of history `kind`, -1 when there is none.
pub fn newest_index(kind: i32) -> i32 {
    HistoryKind::from_i32(kind)
        .and_then(|kind| with_ring(kind, |ring| ring.newest))
        .map_or(-1, |index| index as i32)
}

/// The text at `index` of history `kind` and the character that started the search.
pub fn line_at(kind: i32, index: i32) -> Option<(Rc<CStr>, u8)> {
    let index = usize::try_from(index).ok()?;
    with_ring(HistoryKind::from_i32(kind)?, |ring| {
        ring.line(index)
            .map(|line| (Rc::clone(&line.text), line.separator))
    })
}

/// The next index of history `kind` from `current`, whose line starts with `prefix` when there is
/// one. The walk ends at `start`, where it began.
pub fn step(kind: i32, current: i32, start: i32, prefix: Option<&[u8]>, next_match: bool) -> i32 {
    let Some(kind) = HistoryKind::from_i32(kind) else {
        return start;
    };
    with_ring(kind, |ring| {
        let latest = ring.newest.map_or(-1, |index| index as i32);
        let length = ring.length as i32;
        let mut current = current;
        loop {
            let (next, stop) = advance_history_index(current, latest, length, start, next_match);
            if stop {
                return next;
            }
            let Some(line) = usize::try_from(next).ok().and_then(|next| ring.line(next)) else {
                return start;
            };
            if next == start || prefix.is_none_or(|prefix| line.text.to_bytes().starts_with(prefix))
            {
                return next;
            }
            current = next;
        }
    })
}

/// Steps the circular command-line history index, returning `(next_index, should_stop)`.
fn advance_history_index(
    current: i32,
    latest: i32,
    length: i32,
    fallback: i32,
    next_match: bool,
) -> (i32, bool) {
    let next = if !next_match {
        if current == length {
            latest
        } else if current == 0 && latest != length - 1 {
            length - 1
        } else if current != latest + 1 {
            current - 1
        } else {
            return (fallback, true);
        }
    } else if current == latest || current == length {
        return (length, true);
    } else if current == length - 1 {
        0
    } else {
        current + 1
    };
    if next < 0 {
        (fallback, true)
    } else {
        (next, false)
    }
}

/// The history of a command line that starts with `character`, -1 for none.
pub fn kind_of_character(character: i32) -> i32 {
    history_type(character)
}

/// Makes the line `text` the newest one of history `kind`, or adds its first `length` bytes when the
/// history does not have it. A search in a range (`1;//`) gives the last pattern with length zero.
pub fn add(kind: i32, line: &CStr, length: usize, in_mapping: bool, separator: u8) {
    debug_assert_ne!(kind, -2);
    let Some(kind) = HistoryKind::from_i32(kind) else {
        return;
    };
    let searches = kind.is_search();
    if self::length() == 0
        || searches && crate::value::window::host::command_flags_val() & KEEP_PATTERNS != 0
    {
        return;
    }
    let text = line.to_bytes();
    HISTORIES.with_borrow_mut(|histories| {
        let ring = &mut histories.rings[kind.index()];
        let tick = reovim_base::editor_globals::maptick();
        if searches && in_mapping {
            if tick == histories.last_mapping_tick
                && let Some(newest) = ring.newest
            {
                ring.put(newest, None);
                ring.number -= 1;
                ring.newest = Some(ring_prev(newest, ring.length));
            }
            histories.last_mapping_tick = -1;
        }
        let mut key = line_hash(text, separator, searches);
        if ring.renew(key, text, separator, searches) {
            return;
        }
        let line = match text.get(..length) {
            Some(kept) if length < text.len() => {
                key = line_hash(kept, separator, searches);
                CString::new(kept).unwrap_or_default().into()
            }
            _ => line.into(),
        };
        ring.append(key, line, separator);
        if searches && in_mapping {
            histories.last_mapping_tick = tick;
        }
    });
}
/// `:keeppatterns`.
const KEEP_PATTERNS: i32 = 0x1000;

/// Walks through a history from the oldest line to the newest one.
pub struct HistoryWalk {
    kind: HistoryKind,
    next: Option<usize>,
    take: bool,
}

impl HistoryWalk {
    /// `take`: the walk empties the history, whose lines are then given to [`replace`].
    pub fn new(kind: u8, take: bool) -> Option<Self> {
        let kind = HistoryKind::from_u8(kind)?;
        let next = with_ring(kind, |ring| {
            let newest = ring.newest?;
            let mut first = ring_next(newest, ring.length);
            while ring.line(first).is_none() && first != newest {
                first = ring_next(first, ring.length);
            }
            Some(first)
        });
        Some(Self { kind, next, take })
    }
}

impl Iterator for HistoryWalk {
    type Item = HistoryLine;

    fn next(&mut self) -> Option<HistoryLine> {
        let index = self.next?;
        with_ring(self.kind, |ring| {
            self.next = (ring.newest != Some(index)).then(|| ring_next(index, ring.length));
            if self.take {
                ring.take(index)
            } else {
                ring.line(index).cloned()
            }
        })
    }
}

/// Makes `lines`, the oldest one first, the whole history `kind`.
pub fn replace(kind: usize, lines: Vec<HistoryLine>) {
    let Some(&kind) = HistoryKind::ALL.get(kind) else {
        return;
    };
    with_ring(kind, |ring| {
        ring.newest = lines.len().checked_sub(1);
        ring.number = lines.len() as i32;
        ring.places = lines.into_iter().map(Some).collect();
        ring.hashes = None;
    });
}

fn clear(kind: HistoryKind) -> bool {
    length() != 0 && {
        with_ring(kind, |ring| {
            ring.places = Vec::new();
            ring.newest = None;
            ring.number = 0;
            ring.hashes = Some(HashSet::default());
        });
        true
    }
}

fn delete_matching(kind: HistoryKind, pattern: &CStr) -> bool {
    if length() == 0 || pattern.is_empty() || with_ring(kind, |ring| ring.newest.is_none()) {
        return false;
    }
    let Some(mut regex) = crate::regex::CompiledRegex::compile(pattern, 3) else {
        return false;
    };
    let lines: Vec<Rc<CStr>> = with_ring(kind, |ring| {
        let mut index = ring.newest;
        core::iter::from_fn(|| {
            let line = ring.line(index?)?;
            index =
                Some(ring_prev(index?, ring.length)).filter(|&index| Some(index) != ring.newest);
            Some(Rc::clone(&line.text))
        })
        .collect()
    });
    let matched: Vec<bool> = lines.iter().map(|text| regex.is_match(text)).collect();
    with_ring(kind, |ring| ring.delete_matched(&matched));
    matched.contains(&true)
}

fn delete_number(kind: HistoryKind, number: i32) -> bool {
    HISTORIES.with_borrow_mut(|histories| {
        let ring = &mut histories.rings[kind.index()];
        let (Some(index), Some(newest)) = (ring.find(number), ring.newest) else {
            return false;
        };
        if kind.is_search()
            && reovim_base::editor_globals::maptick() == histories.last_mapping_tick
            && index == newest
        {
            histories.last_mapping_tick = -1;
        }
        ring.delete(index, newest);
        true
    })
}

fn newest_number(kind: HistoryKind) -> i32 {
    with_ring(kind, |ring| {
        ring.newest.map_or(-1, |newest| ring.number_at(newest))
    })
}

/// Name `index` for the completion of a history name.
pub fn reovim_get_history_arg(expansion: &Expand, index: i32) -> *mut u8 {
    let name = match index {
        0..6 => return expansion.write_name([&[b":=@>?/"[index as usize]], b""]),
        6..11 => NAMES[index as usize - 6],
        11 => c"all",
        _ => return ptr::null_mut(),
    };
    name.as_ptr().cast_mut().cast()
}

/// The text of a function argument; an error message for a wrong type.
fn text_argument<'a>(value: Option<&'a Value>, buffer: &'a mut [u8; 65]) -> Option<&'a [u8]> {
    ValueRef::from_value(value?).str_bytes(buffer)
}

/// The history that the function argument `name` names.
fn kind_argument(name: Option<&Value>) -> Option<HistoryKind> {
    let mut buffer = [0; 65];
    HistoryKind::from_i32(history_kind(text_argument(name, &mut buffer)?, false))
}

/// `histadd({history}, {item})`
pub fn histadd(args: &mut [Value], ret: &mut Value) {
    ret.set_number(0);
    if check_secure() {
        return;
    }
    let Some(kind) = kind_argument(args.first()) else {
        return;
    };
    let mut buffer = [0; 65];
    let item = args.get(1);
    let bytes = text_argument(item, &mut buffer).unwrap_or_default();
    if bytes.is_empty() {
        return;
    }
    init();
    let number;
    let text = match item.filter(|item| item.kind == 2).and_then(Value::as_text) {
        Some(text) => text,
        None => {
            number = CString::new(bytes).unwrap_or_default();
            &number
        }
    };
    add(kind.as_i32(), text, bytes.len(), false, 0);
    ret.set_number(1);
}

/// `histdel({history} [, {item}])`
pub fn histdel(args: &mut [Value], ret: &mut Value) {
    ret.set_number(0);
    let mut buffer = [0; 65];
    let Some(name) = text_argument(args.first(), &mut buffer) else {
        return;
    };
    let kind = HistoryKind::from_i32(history_kind(name, false));
    // The second argument is looked at, and its type refused, also without such a history.
    let deleted = match args.get(1) {
        None => kind.is_some_and(clear),
        Some(item) if item.as_number().is_some() => {
            let number = ValueRef::from_value(item).number_or_zero() as i32;
            kind.is_some_and(|kind| delete_number(kind, number))
        }
        item => {
            let mut buffer = [0; 65];
            let pattern = text_argument(item, &mut buffer).unwrap_or_default();
            let pattern = CString::new(pattern).unwrap_or_default();
            kind.is_some_and(|kind| delete_matching(kind, &pattern))
        }
    };
    ret.set_number(i64::from(deleted));
}

/// `histget({history} [, {index}])`
pub fn histget(args: &mut [Value], ret: &mut Value) {
    let mut buffer = [0; 65];
    let Some(name) = text_argument(args.first(), &mut buffer) else {
        ret.set_payload(TypedPayload::Text(ptr::null_mut()));
        return;
    };
    let kind = HistoryKind::from_i32(history_kind(name, false));
    let number = args.get(1).map(|number| number.get_number(None) as i32);
    let text = kind.and_then(|kind| {
        let number = number.unwrap_or_else(|| newest_number(kind));
        with_ring(kind, |ring| {
            let line = ring.line(ring.find(number)?)?;
            Some(crate::value::duplicate_text(line.text.to_bytes()))
        })
    });
    ret.set_payload(TypedPayload::Text(
        text.unwrap_or_else(|| crate::value::duplicate_text(b"")),
    ));
}

/// `histnr({history})`
pub fn histnr(args: &mut [Value], ret: &mut Value) {
    ret.set_number(i64::from(
        kind_argument(args.first()).map_or(-1, newest_number),
    ));
}

#[derive(Debug, PartialEq, Eq)]
enum ExHistoryTarget {
    Range {
        kind_first: i32,
        kind_last: i32,
        consumed: usize,
    },
    InvalidArg,
}

fn parse_ex_history_target_with(
    bytes: &[u8],
    default_kind: impl FnOnce() -> i32,
) -> ExHistoryTarget {
    if bytes
        .first()
        .is_some_and(|&b| b.is_ascii_digit() || b == b'-' || b == b',')
    {
        return ExHistoryTarget::Range {
            kind_first: 0,
            kind_last: 0,
            consumed: 0,
        };
    }
    let consumed = bytes
        .iter()
        .take_while(|&&b| b.is_ascii_alphabetic() || b":=@>/?".contains(&b))
        .count();
    let name = &bytes[..consumed];
    let kind = if name.is_empty() {
        default_kind()
    } else {
        parse_history_kind_bytes(name)
    };
    if kind != -1 {
        ExHistoryTarget::Range {
            kind_first: kind,
            kind_last: kind,
            consumed,
        }
    } else if b"all"
        .get(..name.len())
        .is_some_and(|all| all.eq_ignore_ascii_case(name))
    {
        ExHistoryTarget::Range {
            kind_first: 0,
            kind_last: 4,
            consumed,
        }
    } else {
        ExHistoryTarget::InvalidArg
    }
}

struct ExHistoryArgs {
    kind_first: i32,
    kind_last: i32,
    number_first: i32,
    number_last: i32,
}

fn format_history_row_prefix(out: &mut [u8], marker: u8, number: i32) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    if pos < limit {
        out[pos] = marker;
        pos += 1;
    }
    let mut num_buf = [0u8; 32];
    let n = crate::message::format_into_stack_buf(&mut num_buf, format_args!("{number:>6}  "));
    let take = n.min(limit.saturating_sub(pos));
    out[pos..pos + take].copy_from_slice(&num_buf[..take]);
    pos += take;
    out[pos] = 0;
    pos
}

fn print_history_entry_row(is_newest: bool, number: i32, text: &CStr) {
    msg_putchar(10);
    let mut buf = [0u8; IO_CAPACITY];
    let marker = if is_newest { b'>' } else { b' ' };
    let prefix = format_history_row_prefix(&mut buf, marker, number);
    let max_cols = crate::value::window::host::columns_val() - 10;
    if crate::value::mbyte::screen_size(text.to_bytes()) > max_cols {
        crate::message::trunc_string_into(text.to_bytes(), &mut buf[prefix..], max_cols);
    } else {
        crate::text::strlcpy_bytes(&mut buf[prefix..], text.to_bytes());
    }
    if let Ok(row) = CStr::from_bytes_until_nul(&buf) {
        msg_outtrans(row, 0, false);
    }
}

fn print_history(kind: HistoryKind, args: &ExHistoryArgs) {
    let Some((newest, first, last)) = with_ring(kind, |ring| {
        let newest = ring.newest?;
        let bound = |bound| ring.resolve_bound(newest, bound);
        Some((newest, bound(args.number_first), bound(args.number_last)))
    }) else {
        return;
    };
    if first > last {
        return;
    }
    let mut index = newest;
    while !reovim_base::editor_globals::got_int() {
        // A message can run code that changes the history or 'history'.
        let Some(line) = with_ring(kind, |ring| {
            (newest < ring.length).then(|| {
                index = ring_next(index, ring.length);
                ring.line(index)
                    .map(|line| (line.number, Rc::clone(&line.text)))
            })
        }) else {
            return;
        };
        if let Some((number, text)) = line
            && (first..=last).contains(&number)
            && !msg_filtered(Some(&text))
        {
            print_history_entry_row(index == newest, number, &text);
        }
        if index == newest {
            break;
        }
    }
}

fn run_ex_history(args: ExHistoryArgs) {
    for kind_num in args.kind_first..=args.kind_last {
        if reovim_base::editor_globals::got_int() {
            break;
        }
        let Some(kind) = HistoryKind::from_i32(kind_num) else {
            continue;
        };
        if let Some(name) = kind.name() {
            history_title(name);
        }
        print_history(kind, &args);
    }
}

/// `:history [name] [first][, last]`.
pub fn reovim_ex_history(command: &crate::value::abi_types::Exarg) {
    msg_ext_set_kind(reovim_base::message_kind::MessageKind::ListCmd);
    if length() == 0 {
        message(c"'history' option is zero", 0);
        return;
    }
    // SAFETY: Caller supplies a valid `Exarg` pointer; error globals and cmdline state are live.
    let argument = command.argument();
    let (kind_first, kind_last, consumed) =
        match parse_ex_history_target_with(argument.to_bytes(), || history_type(first_character()))
        {
            ExHistoryTarget::Range {
                kind_first,
                kind_last,
                consumed,
            } => (kind_first, kind_last, consumed),
            ExHistoryTarget::InvalidArg => {
                argument_error(reovim_base::errors::E_TRAILING_ARG, argument);
                return;
            }
        };
    let numbers = &argument[consumed..];
    let (range, end) = reovim_base::text::parse_list_range(numbers.to_bytes());
    if !numbers[end..].is_empty() {
        argument_error(reovim_base::errors::E_TRAILING_ARG, &numbers[end..]);
        return;
    }
    let Some(range) = range else {
        argument_error(reovim_base::errors::E_VAL_TOO_LARGE, argument);
        return;
    };
    let args = ExHistoryArgs {
        kind_first,
        kind_last,
        number_first: range.first.unwrap_or(1),
        number_last: range.last.unwrap_or(-1),
    };
    run_ex_history(args);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring(length: usize, newest: usize, numbers: &[i32]) -> Ring {
        let mut ring = Ring::new();
        ring.length = length;
        ring.newest = Some(newest);
        ring.places = numbers
            .iter()
            .map(|&number| {
                (number != 0).then(|| HistoryLine {
                    number,
                    text: CString::new(number.to_string()).unwrap().into(),
                    separator: 0,
                    timestamp: 0,
                    unknown: None,
                })
            })
            .collect();
        ring
    }

    fn numbers(ring: &Ring) -> Vec<i32> {
        (0..ring.places.len())
            .map(|index| ring.number_at(index))
            .collect()
    }

    #[test]
    fn a_ring_keeps_the_newest_lines_when_its_length_changes() {
        let mut grown = ring(4, 1, &[12, 13, 10, 11]);
        grown.resize(6);
        assert_eq!(
            (numbers(&grown), grown.newest),
            (vec![10, 11, 12, 13], Some(3))
        );
        grown.resize(2);
        assert_eq!((numbers(&grown), grown.newest), (vec![12, 13], Some(1)));
        grown.resize(0);
        assert_eq!((numbers(&grown), grown.newest), (vec![], None));

        // The empty places of a ring that is not full come first.
        let mut partly = ring(10, 1, &[1, 2]);
        partly.resize(5);
        assert_eq!(
            (numbers(&partly), partly.newest),
            (vec![0, 0, 0, 1, 2], Some(4))
        );
    }

    #[test]
    fn lines_are_found_by_number_and_counted_back() {
        let ring = ring(4, 1, &[12, 13, 10, 11]);
        assert_eq!(ring.find(13), Some(1));
        assert_eq!(ring.find(10), Some(2));
        assert_eq!(ring.find(9), None);
        assert_eq!(ring.find(99), None);
        assert_eq!(ring.find(0), None);
        assert_eq!(ring.find(-1), Some(1));
        assert_eq!(ring.find(-4), Some(2));
        assert_eq!(ring.find(-5), None);
        assert_eq!(ring.find(i32::MIN), None);
        assert_eq!(ring.resolve_bound(1, 5), 5);
        assert_eq!(ring.resolve_bound(1, -1), 13);
        assert_eq!(ring.resolve_bound(1, -4), 10);
        assert_eq!(ring.resolve_bound(1, -5), 0);
    }

    #[test]
    fn deleted_lines_leave_no_gap() {
        let mut one = ring(4, 1, &[12, 13, 10, 11]);
        one.delete(2, 1);
        assert_eq!((numbers(&one), one.newest), (vec![13, 0, 11, 12], Some(0)));

        let mut matched = ring(4, 1, &[12, 13, 10, 11]);
        matched.delete_matched(&[false, true, false, true]);
        assert_eq!(
            (numbers(&matched), matched.newest),
            (vec![11, 13, 0, 0], Some(1))
        );
        matched.delete_matched(&[true, true]);
        assert_eq!(matched.newest, None);

        // The place of the only line stays the newest one, and is empty.
        let mut last = ring(3, 0, &[7]);
        last.delete(0, 0);
        assert_eq!((last.newest, last.find(-1)), (Some(2), None));
        last.append(line_hash(b"next", 0, false), c"next".into(), 0);
        assert_eq!(last.newest, Some(0));
    }

    #[test]
    fn an_old_line_becomes_the_newest_one() {
        let mut ring = ring(3, 2, &[1, 2, 3]);
        ring.number = 3;
        assert!(!ring.renew(line_hash(b"4", 0, false), b"4", 0, false));
        assert!(ring.renew(line_hash(b"1", 0, false), b"1", 0, false));
        assert_eq!(numbers(&ring), [2, 3, 4]);
        assert_eq!(ring.line(2).map(|line| &*line.text), Some(c"1"));
        ring.append(line_hash(b"4", 0, false), c"4".into(), 0);
        assert_eq!((numbers(&ring), ring.newest), (vec![5, 3, 4], Some(0)));
        assert!(ring.renew(line_hash(b"4", 0, false), b"4", 0, false));
        // The separator counts for searches only.
        assert!(!ring.renew(line_hash(b"4", b'/', true), b"4", b'/', true));
    }

    #[test]
    fn a_step_goes_around_the_ring_and_stops_at_its_ends() {
        assert_eq!(advance_history_index(5, 4, 5, 5, false), (4, false));
        assert_eq!(advance_history_index(0, 2, 5, 0, false), (4, false));
        assert_eq!(advance_history_index(3, 2, 5, 9, false), (9, true));
        assert_eq!(advance_history_index(4, 4, 5, 0, true), (5, true));
        assert_eq!(advance_history_index(4, 1, 5, 0, true), (0, false));
        assert_eq!(advance_history_index(2, 1, 5, 0, true), (3, false));
    }

    #[test]
    fn parses_history_names_prefixes_and_shorthands() {
        assert_eq!(parse_history_kind_bytes(b"cmd"), 0);
        assert_eq!(parse_history_kind_bytes(b"C"), 0);
        assert_eq!(parse_history_kind_bytes(b"search"), 1);
        assert_eq!(parse_history_kind_bytes(b"EX"), 2);
        assert_eq!(parse_history_kind_bytes(b"input"), 3);
        assert_eq!(parse_history_kind_bytes(b"debug"), 4);
        assert_eq!(parse_history_kind_bytes(b":"), 0);
        assert_eq!(parse_history_kind_bytes(b"/"), 1);
        assert_eq!(parse_history_kind_bytes(b"?"), 1);
        assert_eq!(parse_history_kind_bytes(b"="), 2);
        assert_eq!(parse_history_kind_bytes(b"@"), 3);
        assert_eq!(parse_history_kind_bytes(b">"), 4);
        assert_eq!(parse_history_kind_bytes(b"cmdx"), -1);
        assert_eq!(parse_history_kind_bytes(b""), -1);
    }

    #[test]
    fn history_kind_roundtrips_and_validates_bounds() {
        use super::HistoryKind;
        for (idx, kind) in HistoryKind::ALL.iter().copied().enumerate() {
            assert_eq!(HistoryKind::from_i32(idx as i32), Some(kind));
            assert_eq!(HistoryKind::from_u8(idx as u8), Some(kind));
            assert_eq!(kind.index(), idx);
            assert_eq!(kind.as_i32(), idx as i32);
        }
        assert_eq!(HistoryKind::from_i32(-1), None);
        assert_eq!(HistoryKind::from_i32(5), None);
        assert_eq!(HistoryKind::from_u8(5), None);
        assert!(HistoryKind::Search.is_search());
        assert!(!HistoryKind::Cmd.is_search());
    }

    #[test]
    fn formats_history_row_prefix_with_marker_and_width() {
        let mut buf = [0xAAu8; 32];
        let n = super::format_history_row_prefix(&mut buf, b'>', 42);
        assert_eq!(&buf[..n], b">    42  ");
        assert_eq!(buf[n], 0);

        let n2 = super::format_history_row_prefix(&mut buf, b' ', 123);
        assert_eq!(&buf[..n2], b"    123  ");
        assert_eq!(buf[n2], 0);

        assert_eq!(super::format_history_row_prefix(&mut [], b'>', 1), 0);
    }

    #[test]
    fn computes_history_resize_plans_across_shrink_grow_and_empty() {
        assert_eq!(
            super::compute_history_resize_plan(5, 3, -1),
            super::HistoryResizePlan {
                older: 0,
                recent: 0,
                start_older: 0,
                start_recent: 0,
                new_newest: -1,
            }
        );
        assert_eq!(
            super::compute_history_resize_plan(5, 0, 2),
            super::HistoryResizePlan {
                older: 0,
                recent: 0,
                start_older: 5,
                start_recent: 3,
                new_newest: -1,
            }
        );
        assert_eq!(
            super::compute_history_resize_plan(5, 3, 4),
            super::HistoryResizePlan {
                older: 0,
                recent: 3,
                start_older: 5,
                start_recent: 2,
                new_newest: 2,
            }
        );
        assert_eq!(
            super::compute_history_resize_plan(5, 3, 1),
            super::HistoryResizePlan {
                older: 1,
                recent: 2,
                start_older: 4,
                start_recent: 0,
                new_newest: 2,
            }
        );
        assert_eq!(
            super::compute_history_resize_plan(3, 5, 1),
            super::HistoryResizePlan {
                older: 1,
                recent: 2,
                start_older: 2,
                start_recent: 0,
                new_newest: 2,
            }
        );
    }

    #[test]
    fn parses_ex_history_targets() {
        use super::{ExHistoryTarget, parse_ex_history_target_with};
        assert_eq!(
            parse_ex_history_target_with(b"1,5", || 0),
            ExHistoryTarget::Range {
                kind_first: 0,
                kind_last: 0,
                consumed: 0,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"-3", || 0),
            ExHistoryTarget::Range {
                kind_first: 0,
                kind_last: 0,
                consumed: 0,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"all 1,2", || 0),
            ExHistoryTarget::Range {
                kind_first: 0,
                kind_last: 4,
                consumed: 3,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"AL -1", || 0),
            ExHistoryTarget::Range {
                kind_first: 0,
                kind_last: 4,
                consumed: 2,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"search -2", || 0),
            ExHistoryTarget::Range {
                kind_first: 1,
                kind_last: 1,
                consumed: 6,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"", || 1),
            ExHistoryTarget::Range {
                kind_first: 1,
                kind_last: 1,
                consumed: 0,
            }
        );
        assert_eq!(
            parse_ex_history_target_with(b"unknown", || 0),
            ExHistoryTarget::InvalidArg
        );
    }
}
