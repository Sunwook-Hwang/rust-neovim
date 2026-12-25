//! The keys that wait to be read: stuffed text, the text a redo repeats, the text being recorded
//! and the typeahead. One owned value per editor thread; nothing outside holds a pointer into it.
use crate::editor_globals;
use crate::key_text::{
    StuffChunk, emit_redo_lit_chunks, emit_stuff_special_chunks, encoded_character, encoded_key,
};
use std::cell::RefCell;
use std::io::Write;
use std::mem::ManuallyDrop;
use std::rc::Rc;

/// Longest left-hand side of a mapping (`MAXMAPLEN`).
pub const MAX_MAPPING: i32 = 50;
/// Free bytes kept in front of the typeahead, for the text of a mapping that replaces its keys.
const FRONT_ROOM: usize = MAX_MAPPING as usize + 4;
/// More typeahead than this is refused (E74).
const MAX_TYPEAHEAD: usize = i32::MAX as usize - 5 * FRONT_ROOM;
/// An empty queue keeps its memory for the next keys up to this size.
const KEPT_CAPACITY: usize = 4096;

fn clear_and_shrink(bytes: &mut Vec<u8>) {
    bytes.clear();
    bytes.shrink_to(KEPT_CAPACITY);
}

/// Text that is read from its start and written at one insertion point, which is either the end or
/// (after `start_prepend`) the start of the unread text.
///
/// The text is split at the insertion point, so nothing behind it moves when bytes are read, stuffed
/// or removed there. A byte moves at most once, from `before` to `after`: every operation is
/// amortized O(1) per byte, however much text is still waiting.
#[derive(Default)]
pub struct InputQueue {
    /// Text before the insertion point; `before[..read_pos]` has been read.
    before: Vec<u8>,
    read_pos: usize,
    /// Text after the insertion point, last byte first.
    after: Vec<u8>,
}

impl InputQueue {
    const fn new() -> Self {
        Self {
            before: Vec::new(),
            read_pos: 0,
            after: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.read_pos == self.before.len() && self.after.is_empty()
    }

    fn unread_before(&self) -> &[u8] {
        &self.before[self.read_pos..]
    }

    /// Takes all unread text.
    pub fn take_text(&mut self) -> Vec<u8> {
        let mut text = std::mem::take(&mut self.before);
        text.drain(..self.read_pos);
        self.read_pos = 0;
        text.extend(self.after.drain(..).rev());
        text
    }

    /// Moves the insertion point to the start of the unread text.
    pub fn start_prepend(&mut self) {
        if self.read_pos < self.before.len() {
            self.after.extend(self.before[self.read_pos..].iter().rev());
        }
        self.before.clear();
        self.read_pos = 0;
    }

    pub fn append(&mut self, bytes: &[u8]) {
        // Drop the read bytes once they are the larger part, so a queue that is never read empty
        // does not grow without bound.
        if self.read_pos > self.before.len() / 2 {
            self.before.drain(..self.read_pos);
            self.read_pos = 0;
        }
        self.before.extend_from_slice(bytes);
    }

    pub fn append_key(&mut self, key: i32) {
        encoded_key(key, |bytes| self.append(bytes));
    }

    pub fn append_character(&mut self, character: i32) {
        encoded_character(character, |bytes| self.append(bytes));
    }

    pub fn append_number(&mut self, number: i32) {
        self.append(b"");
        write!(self.before, "{number}").expect("a Vec takes every write");
    }

    /// Removes `length` bytes before the insertion point, or nothing when there are fewer.
    pub fn delete_tail(&mut self, length: usize) {
        if length <= self.unread_before().len() {
            self.before.truncate(self.before.len() - length);
        }
    }

    /// The next byte, taken out when `advance`; 0 when there is none.
    fn read_byte(&mut self, advance: bool) -> u8 {
        let Some(&byte) = self.before.get(self.read_pos) else {
            let next = if advance {
                self.after.pop()
            } else {
                self.after.last().copied()
            };
            if self.after.is_empty() {
                self.after.shrink_to(KEPT_CAPACITY);
            }
            return next.unwrap_or(0);
        };
        if advance {
            self.read_pos += 1;
            if self.read_pos == self.before.len() {
                clear_and_shrink(&mut self.before);
                self.read_pos = 0;
            }
        }
        byte
    }

    fn clear(&mut self) {
        clear_and_shrink(&mut self.before);
        self.read_pos = 0;
        clear_and_shrink(&mut self.after);
    }
}

/// The text of the last repeatable command and of the one before it. Text is only ever added, so a
/// save shares it: it is copied when one of the two owners writes.
#[derive(Default)]
pub struct Redo {
    current: Option<Rc<Vec<u8>>>,
    previous: Option<Rc<Vec<u8>>>,
}

/// What `save_redo` took; `restore_redo` puts it back.
#[must_use]
pub struct SavedRedo(Redo);

impl Redo {
    const fn new() -> Self {
        Self {
            current: None,
            previous: None,
        }
    }

    pub fn text(&self, old: bool) -> &[u8] {
        let text = if old { &self.previous } else { &self.current };
        text.as_deref().map_or(&[], Vec::as_slice)
    }

    pub fn append(&mut self, bytes: &[u8]) {
        if !bytes.is_empty() {
            Rc::make_mut(self.current.get_or_insert_default()).extend_from_slice(bytes);
        }
    }

    pub fn append_key(&mut self, key: i32) {
        encoded_key(key, |bytes| self.append(bytes));
    }

    pub fn append_character(&mut self, character: i32) {
        encoded_character(character, |bytes| self.append(bytes));
    }

    pub fn append_number(&mut self, number: i32) {
        let text = Rc::make_mut(self.current.get_or_insert_default());
        write!(text, "{number}").expect("a Vec takes every write");
    }

    /// Adds typed `text` so that a redo inserts it literally. `whole`: it is not the start of a
    /// longer text; then a digit at its end needs an escape.
    pub fn append_literally(&mut self, text: &[u8], whole: bool) {
        emit_redo_lit_chunks(text, whole, |chunk| match chunk {
            StuffChunk::Slice(bytes) => self.append(bytes),
            StuffChunk::Char(character) => self.append_character(character),
        });
    }

    /// Adds `text` that may hold special keys.
    pub fn append_special(&mut self, text: &[u8]) {
        emit_stuff_special_chunks(text, true, |chunk| match chunk {
            StuffChunk::Slice(bytes) => self.append(bytes),
            StuffChunk::Char(character) => self.append_character(character),
        });
    }

    /// Starts the text of a new command, in the memory of the oldest one.
    pub fn start_command(&mut self) {
        let oldest = std::mem::replace(&mut self.previous, self.current.take());
        self.current = oldest.and_then(|mut text| {
            clear_and_shrink(Rc::get_mut(&mut text)?);
            Some(text)
        });
    }

    /// Forgets the text of the command that was started last.
    pub fn cancel_command(&mut self) {
        self.current = self.previous.take();
    }

    fn save(&mut self) -> Self {
        Self {
            current: self.current.clone(),
            previous: self.previous.take(),
        }
    }
}

/// Text typed or put in front of the typed keys by mappings, with one remap flag per byte.
///
/// The text lies behind free room, so a mapping replaces its keys at the start without moving what
/// follows. An insert or delete moves the shorter side of the text; the room in front grows with
/// the text, so inserting at the start is amortized O(1) per byte.
pub struct Typeahead {
    bytes: Vec<u8>,
    noremap: Vec<u8>,
    start: usize,
    mapped: i32,
    silent: i32,
    no_abbreviation: i32,
    changed: i32,
    room: Room,
}

impl Typeahead {
    const fn new(changed: i32) -> Self {
        Self {
            bytes: Vec::new(),
            noremap: Vec::new(),
            start: 0,
            mapped: 0,
            silent: 0,
            no_abbreviation: 0,
            changed,
            room: Room::new(),
        }
    }

    pub fn text(&self) -> &[u8] {
        &self.bytes[self.start..]
    }

    /// The remap flags of `text()`.
    pub fn flags(&self) -> &[u8] {
        &self.noremap[self.start..]
    }

    pub fn len(&self) -> i32 {
        self.text().len() as i32
    }

    pub fn is_empty(&self) -> bool {
        self.text().is_empty()
    }

    /// Bytes at the start that come from a mapping.
    pub fn mapped(&self) -> i32 {
        self.mapped
    }

    /// Whether the first key comes from a silent mapping.
    pub fn is_silent(&self) -> bool {
        self.silent > 0
    }

    /// Bytes at the start that no abbreviation applies to.
    pub fn no_abbreviation(&self) -> i32 {
        self.no_abbreviation
    }

    pub fn set_no_abbreviation(&mut self, length: i32) {
        self.no_abbreviation = length;
    }

    /// Changes whenever the text does; never 0.
    pub fn change_count(&self) -> i32 {
        self.changed
    }

    pub fn count_change(&mut self) {
        self.changed = next_change(self.changed);
    }

    pub fn set_byte(&mut self, at: usize, byte: u8) {
        self.bytes[self.start + at] = byte;
    }

    /// How many bytes one read of typed keys may add, with their escapes and a NUL: always one key.
    pub fn read_room(&self) -> usize {
        self.room
            .size
            .saturating_sub(self.room.start + self.text().len())
            .max(4)
    }

    /// Adds keys that were just typed.
    pub fn append_typed(&mut self, keys: &[u8]) {
        self.drop_read_text();
        self.bytes.extend_from_slice(keys);
        self.noremap.resize(self.bytes.len(), 0);
    }

    /// Drops the room in front once it is the larger part of the memory in use.
    fn drop_read_text(&mut self) {
        if self.start > 2 * FRONT_ROOM + self.text().len() {
            self.bytes.drain(FRONT_ROOM..self.start);
            self.noremap.drain(FRONT_ROOM..self.start);
            self.start = FRONT_ROOM;
        }
    }

    fn make_front_room(&mut self, needed: usize) {
        if needed <= self.start {
            return;
        }
        let extra = needed + FRONT_ROOM + self.text().len() / 2;
        let end = self.bytes.len();
        for plane in [&mut self.bytes, &mut self.noremap] {
            plane.resize(end + extra, 0);
            plane.copy_within(self.start..end, self.start + extra);
        }
        self.start += extra;
    }

    /// Puts `keys` in at `offset`. `noremap`: how many of them are not remapped, or a `REMAP_`
    /// value for all. Returns false when the typeahead would become too long.
    pub fn insert(
        &mut self,
        keys: &[u8],
        noremap: i32,
        offset: usize,
        not_typed: bool,
        silent: bool,
    ) -> bool {
        let length = self.text().len();
        if keys.len() > MAX_TYPEAHEAD || length > MAX_TYPEAHEAD - keys.len() {
            return false;
        }
        self.room.insert(keys.len(), length, offset);
        if offset <= length - offset {
            self.make_front_room(keys.len());
            let from = self.start;
            self.start -= keys.len();
            if offset > 0 {
                self.bytes.copy_within(from..from + offset, self.start);
                self.noremap.copy_within(from..from + offset, self.start);
            }
        } else {
            self.drop_read_text();
            let (at, end) = (self.start + offset, self.bytes.len());
            for plane in [&mut self.bytes, &mut self.noremap] {
                plane.resize(end + keys.len(), 0);
                plane.copy_within(at..end, at + keys.len());
            }
        }
        let at = self.start + offset;
        self.bytes[at..at + keys.len()].copy_from_slice(keys);
        fill_remap_flags(&mut self.noremap[at..at + keys.len()], noremap);

        let (added, offset) = (keys.len() as i32, offset as i32);
        if not_typed || self.mapped > offset {
            self.mapped += added;
        }
        if silent || self.silent > offset {
            self.silent += added;
            editor_globals::set_cmd_silent(true);
        }
        if self.no_abbreviation != 0 && offset == 0 {
            self.no_abbreviation += added;
        }
        true
    }

    /// Takes out `length` bytes at `offset`, or as many as there are.
    pub fn delete(&mut self, length: usize, offset: usize) {
        let waiting = self.text().len();
        let offset = offset.min(waiting);
        let length = length.min(waiting - offset);
        let at = self.start + offset;
        self.room.delete(length, offset);
        if offset <= waiting - offset - length {
            if offset > 0 {
                self.bytes.copy_within(self.start..at, self.start + length);
                self.noremap
                    .copy_within(self.start..at, self.start + length);
            }
            self.start += length;
        } else {
            self.bytes.drain(at..at + length);
            self.noremap.drain(at..at + length);
        }
        if length == waiting {
            self.release_text();
        }
        if self.mapped | self.silent | self.no_abbreviation != 0 {
            for count in [
                &mut self.mapped,
                &mut self.silent,
                &mut self.no_abbreviation,
            ] {
                *count = count_after_delete(*count, offset as i32, length as i32);
            }
        }
    }

    /// Keeps the front room, for the next key, and not more memory than a few keys need.
    fn release_text(&mut self) {
        for plane in [&mut self.bytes, &mut self.noremap] {
            plane.truncate(FRONT_ROOM);
            plane.shrink_to(KEPT_CAPACITY);
        }
        self.start = self.bytes.len();
    }

    /// Drops the text, or only what mappings put at its start.
    pub fn flush(&mut self, only_mapped: bool) {
        let mapped = only_mapped.then_some(self.mapped.max(0) as usize);
        let Room { size, start } = self.room;
        self.delete(mapped.unwrap_or(self.text().len()), 0);
        self.room = Room { size, start };
        self.room.flush(mapped);
        (self.mapped, self.silent, self.no_abbreviation) = (0, 0, 0);
    }
}

/// The place of the typeahead in the buffer that nvim has for it.
///
/// What is free after the text is what one read of typed keys may take, and that decides which keys of
/// a burst are typeahead already when a prompt or an error comes. `Typeahead` keeps its bytes elsewhere.
struct Room {
    size: usize,
    start: usize,
}

impl Room {
    const fn new() -> Self {
        Self {
            size: 5 * (MAX_MAPPING as usize + 3),
            start: FRONT_ROOM,
        }
    }

    /// `ins_typebuf()`: `added` bytes go in at `offset` of the `waiting` ones.
    fn insert(&mut self, added: usize, waiting: usize, offset: usize) {
        if offset == 0 && added <= self.start {
            self.start -= added;
        } else if waiting == 0 && self.size >= added + 3 * FRONT_ROOM {
            self.start = (self.size - added - 3 * FRONT_ROOM) / 2;
        } else {
            *self = Self {
                size: waiting + added + 5 * FRONT_ROOM,
                start: FRONT_ROOM,
            };
        }
    }

    /// `del_typebuf()`: `length` bytes at `offset` go.
    fn delete(&mut self, length: usize, offset: usize) {
        if offset == 0 && self.size >= self.start + length + 3 * MAX_MAPPING as usize + 3 {
            self.start += length;
        } else {
            self.start = self.start.min(MAX_MAPPING as usize);
        }
    }

    /// `flush_buffers()`: `mapped` bytes at the start go, or all of the text.
    fn flush(&mut self, mapped: Option<usize>) {
        self.start = mapped.map_or(MAX_MAPPING as usize, |length| self.start + length);
    }
}

fn next_change(changed: i32) -> i32 {
    match changed.wrapping_add(1) {
        0 => 1,
        next => next,
    }
}

fn fill_remap_flags(flags: &mut [u8], noremap: i32) {
    let (value, count) = match noremap {
        -3 => (4, 1),
        -2 => (2, flags.len()),
        ..0 => (1, flags.len()),
        count => (1, count as usize),
    };
    let marked = count.min(flags.len());
    flags[..marked].fill(value);
    flags[marked..].fill(0);
}

/// A number of bytes at the start of the typeahead, after `length` bytes at `offset` are gone.
fn count_after_delete(count: i32, offset: i32, length: i32) -> i32 {
    if count > offset {
        (count - length).max(offset)
    } else {
        count
    }
}

/// The character given back with `vungetc()`, with the state it was read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UngotKey {
    pub character: i32,
    pub modifiers: i32,
    pub mouse_grid: i32,
    pub mouse_row: i32,
    pub mouse_column: i32,
    pub stuffed: bool,
}

pub struct KeyInput {
    /// Text to read before anything else.
    pub stuffed: InputQueue,
    /// The text a redo reads, after `stuffed`.
    pub repeated: InputQueue,
    pub recorded: InputQueue,
    pub redo: Redo,
    /// The last insert is being repeated: its redo text stays as it is.
    pub redo_blocked: bool,
    /// How far `read_redo_key` has read the redo text.
    redo_read: usize,
    pub typeahead: Typeahead,
    script_typeaheads: Vec<Typeahead>,
    /// The memory of a typeahead that ended, for the next one: `:normal` starts one each time.
    spare: (Vec<u8>, Vec<u8>),
    pub ungot: Option<UngotKey>,
}

/// What `save_typeahead` took; `restore_typeahead` puts it back.
#[must_use]
pub struct SavedTypeahead {
    typeahead: Typeahead,
    ungot: Option<UngotKey>,
    stuffed: InputQueue,
    repeated: InputQueue,
}

impl KeyInput {
    const fn new() -> Self {
        Self {
            stuffed: InputQueue::new(),
            repeated: InputQueue::new(),
            recorded: InputQueue::new(),
            redo: Redo::new(),
            redo_blocked: false,
            redo_read: 0,
            typeahead: Typeahead::new(1),
            script_typeaheads: Vec::new(),
            spare: (Vec::new(), Vec::new()),
            ungot: None,
        }
    }

    pub fn nothing_stuffed(&self) -> bool {
        self.stuffed.is_empty() && self.repeated.is_empty()
    }

    /// The next stuffed byte, 0 when there is none.
    pub fn read_stuffed(&mut self, advance: bool) -> u8 {
        match self.stuffed.read_byte(advance) {
            0 => self.repeated.read_byte(advance),
            byte => byte,
        }
    }

    /// Lets the next keys be read from `text`, which may hold special keys.
    pub fn stuff_special(&mut self, text: &[u8]) {
        emit_stuff_special_chunks(text, false, |chunk| match chunk {
            StuffChunk::Slice(bytes) => self.stuffed.append(bytes),
            StuffChunk::Char(character) => self.stuffed.append_character(character),
        });
    }

    /// Text stuffed from now on is read before the text that waits.
    pub fn start_stuff(&mut self) {
        self.stuffed.start_prepend();
        self.repeated.start_prepend();
    }

    pub fn drop_stuffed(&mut self) {
        self.stuffed.clear();
        self.repeated.clear();
    }

    /// The key given back, unless stuffed text goes first.
    pub fn ungot_key(&self) -> Option<UngotKey> {
        self.ungot
            .filter(|key| key.stuffed || self.nothing_stuffed())
    }

    /// Reads the redo text from its start again; false when there is none.
    pub fn start_reading_redo(&mut self, old: bool) -> bool {
        self.redo_read = 0;
        !self.redo.text(old).is_empty()
    }

    /// The next key of the redo text, 0 at its end.
    pub fn read_redo_key(&mut self, old: bool) -> i32 {
        crate::key_text::read_redo_step(self.redo.text(old), &mut self.redo_read)
    }

    /// Lets the rest of the redo text be read as keys.
    pub fn repeat_rest_of_redo(&mut self, old: bool) {
        loop {
            match self.read_redo_key(old) {
                0 => break,
                key => self.repeated.append_character(key),
            }
        }
    }

    fn take_typeahead(&mut self) -> Typeahead {
        let mut fresh = Typeahead::new(next_change(self.typeahead.changed));
        (fresh.bytes, fresh.noremap) = std::mem::take(&mut self.spare);
        std::mem::replace(&mut self.typeahead, fresh)
    }

    /// Goes back to the typeahead from before `take_typeahead`.
    fn put_typeahead_back(&mut self, outer: Typeahead) {
        let mut ended = std::mem::replace(&mut self.typeahead, outer);
        clear_and_shrink(&mut ended.bytes);
        clear_and_shrink(&mut ended.noremap);
        self.spare = (ended.bytes, ended.noremap);
    }

    /// A script starts: its keys are read before the typeahead there is.
    pub fn start_script(&mut self) {
        let outer = self.take_typeahead();
        self.script_typeaheads.push(outer);
        editor_globals::set_typebuf_was_filled(false);
    }

    /// The script ends: go on with the typeahead from before it.
    pub fn end_script(&mut self) {
        if let Some(outer) = self.script_typeaheads.pop() {
            self.put_typeahead_back(outer);
        }
    }
}

thread_local! {
    // It lives as long as the process. Without a destructor to register, a look at it is a few
    // instructions, and every key takes about ten of them.
    static KEYS: ManuallyDrop<RefCell<KeyInput>> =
        const { ManuallyDrop::new(RefCell::new(KeyInput::new())) };
}

/// Runs `f` on the waiting keys. `f` must not call back into the editor.
#[inline]
pub fn with<R>(f: impl FnOnce(&mut KeyInput) -> R) -> R {
    KEYS.with(|keys| f(&mut keys.borrow_mut()))
}

/// Runs `change` on the redo text, unless that is blocked.
pub fn change_redo(change: impl FnOnce(&mut Redo)) {
    with(|keys| {
        if !keys.redo_blocked {
            change(&mut keys.redo);
        }
    });
}

/// Keeps the redo text for `restore_redo`; commands until then change their own copy.
pub fn save_redo() -> SavedRedo {
    with(|keys| SavedRedo(keys.redo.save()))
}

pub fn restore_redo(saved: SavedRedo) {
    with(|keys| keys.redo = saved.0);
}

/// Puts all waiting keys aside: what is read until `restore_typeahead` is typed or stuffed later.
pub fn save_typeahead() -> SavedTypeahead {
    editor_globals::set_typebuf_was_filled(false);
    with(|keys| SavedTypeahead {
        typeahead: keys.take_typeahead(),
        ungot: keys.ungot.take(),
        stuffed: std::mem::take(&mut keys.stuffed),
        repeated: std::mem::take(&mut keys.repeated),
    })
}

pub fn restore_typeahead(saved: SavedTypeahead) {
    with(|keys| {
        keys.put_typeahead_back(saved.typeahead);
        keys.ungot = saved.ungot;
        keys.stuffed = saved.stuffed;
        keys.repeated = saved.repeated;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain(queue: &mut InputQueue) -> Vec<u8> {
        std::iter::from_fn(|| Some(queue.read_byte(true)).filter(|&byte| byte != 0)).collect()
    }

    #[test]
    fn stuffed_text_is_read_before_the_text_that_was_waiting() {
        let mut queue = InputQueue::default();
        queue.append(b"outer");
        assert_eq!(queue.read_byte(true), b'o');
        queue.start_prepend();
        queue.append(b"in");
        queue.append(b"ner-");
        assert_eq!(queue.read_byte(false), b'i');
        assert_eq!(queue.read_byte(true), b'i');
        queue.start_prepend();
        queue.append(b"<");
        assert_eq!(drain(&mut queue), b"<nner-uter");
        assert!(queue.is_empty());
        queue.append(b"abc");
        queue.start_prepend();
        queue.append_number(-12);
        queue.append_key(0);
        assert_eq!(queue.take_text(), b"-12\x80\xff\x58abc");
        assert!(queue.is_empty());
    }

    #[test]
    fn delete_tail_removes_only_unread_text_before_the_insertion_point() {
        let mut queue = InputQueue::default();
        queue.append(b"waiting");
        queue.start_prepend();
        queue.append(b"abc");
        queue.read_byte(true);
        queue.delete_tail(3);
        queue.delete_tail(1);
        queue.append(b"x");
        assert_eq!(drain(&mut queue), b"bxwaiting");
    }

    #[test]
    fn a_queue_that_is_never_read_empty_stays_small() {
        let mut queue = InputQueue::default();
        queue.append(b"ab");
        for _ in 0..1000 {
            queue.append(b"c");
            queue.read_byte(true);
        }
        assert!(queue.before.len() < 10);
        assert_eq!(drain(&mut queue), b"cc");
    }

    #[test]
    fn a_saved_redo_is_not_changed_by_later_commands() {
        let mut redo = Redo::default();
        redo.append(b"old");
        redo.start_command();
        redo.append(b"now");
        let outer = redo.save();
        assert_eq!((redo.text(false), redo.text(true)), (&b"now"[..], &b""[..]));
        let inner = redo.save();
        redo.append(b"+more");
        redo.start_command();
        redo.append_number(7);
        assert_eq!(redo.text(true), b"now+more");
        assert_eq!(inner.text(false), b"now");
        redo = outer;
        assert_eq!(
            (redo.text(false), redo.text(true)),
            (&b"now"[..], &b"old"[..])
        );
        redo.cancel_command();
        assert_eq!((redo.text(false), redo.text(true)), (&b"old"[..], &b""[..]));
    }

    #[test]
    fn a_new_command_uses_the_memory_of_the_oldest_one() {
        let mut redo = Redo::default();
        for text in [b"first", b"other"] {
            redo.start_command();
            redo.append(text);
        }
        let memory = redo.text(true).as_ptr();
        redo.start_command();
        redo.append(b"third");
        assert_eq!(redo.text(false).as_ptr(), memory);
    }

    #[test]
    fn typeahead_keeps_text_and_flags_together() {
        let mut keys = Typeahead::new(1);
        keys.append_typed(b"abcdef");
        assert!(keys.insert(b"XY", -1, 2, false, false));
        assert_eq!(keys.text(), b"abXYcdef");
        assert_eq!(keys.flags(), [0, 0, 1, 1, 0, 0, 0, 0]);
        assert_eq!(keys.mapped(), 0);
        assert!(keys.insert(b"map", 1, 0, true, false));
        assert_eq!(keys.text(), b"mapabXYcdef");
        assert_eq!(keys.flags()[..4], [1, 0, 0, 0]);
        assert_eq!(keys.mapped(), 3);
        assert!(keys.insert(b"!", -2, 11, false, false));
        assert_eq!((keys.text()[11], keys.flags()[11]), (b'!', 2));
        keys.delete(2, 1);
        assert_eq!((keys.text(), keys.mapped()), (&b"mabXYcdef!"[..], 1));
        keys.delete(3, 6);
        assert_eq!(keys.text(), b"mabXYc!");
        assert_eq!(keys.flags(), [1, 0, 0, 1, 1, 0, 2]);
        keys.flush(true);
        assert_eq!((keys.text(), keys.mapped()), (&b"abXYc!"[..], 0));
        keys.flush(false);
        assert!(keys.is_empty());
    }

    #[test]
    fn a_mapping_that_replaces_its_key_does_not_move_the_rest() {
        let mut keys = Typeahead::new(1);
        keys.append_typed(&[b'x'; 100_000]);
        assert!(keys.insert(b"aaaa", 0, 0, true, false));
        let last = keys.text().last().map(std::ptr::from_ref);
        for _ in 0..1000 {
            keys.delete(4, 0);
            assert!(keys.insert(b"aaaa", 0, 0, true, false));
        }
        assert_eq!(keys.text().last().map(std::ptr::from_ref), last);
        assert_eq!((keys.len(), keys.mapped()), (100_004, 4));
        keys.delete(100_004, 0);
        assert!(keys.bytes.capacity() <= KEPT_CAPACITY);
    }

    #[test]
    fn typeahead_that_is_never_read_empty_stays_small() {
        let mut keys = Typeahead::new(1);
        keys.append_typed(b"ab");
        for _ in 0..10_000 {
            keys.append_typed(b"c");
            keys.delete(1, 0);
        }
        assert_eq!(keys.text(), b"cc");
        assert!(keys.bytes.len() < 4 * FRONT_ROOM);
    }

    #[test]
    fn a_read_takes_what_fits_in_the_buffer_of_nvim() {
        let mut keys = Typeahead::new(1);
        assert_eq!(keys.read_room(), 211);
        keys.append_typed(b"abc");
        assert_eq!(keys.read_room(), 208);
        keys.delete(1, 0);
        assert_eq!(keys.read_room(), 208);
        // Keys that are read move the text to the end of the buffer, until it goes back to the start.
        keys.delete(2, 0);
        for _ in 0..55 {
            keys.append_typed(b"x");
            keys.delete(1, 0);
        }
        assert_eq!(keys.read_room(), 153);
        keys.append_typed(b"x");
        keys.delete(1, 0);
        assert_eq!(keys.read_room(), 215);
        // A text that does not fit in front of the waiting one makes the buffer larger.
        keys.append_typed(b"x");
        assert!(keys.insert(&[b'm'; 400], 0, 0, true, false));
        assert_eq!(keys.read_room(), 216);
        keys.flush(true);
        assert_eq!((keys.text(), keys.read_room()), (&b"x"[..], 216));
        keys.flush(false);
        assert_eq!(keys.read_room(), 621);
        // One that fits in an empty buffer goes to its middle.
        assert!(keys.insert(&[b'm'; 60], 0, 0, true, false));
        assert_eq!(keys.read_room(), 387);
    }

    #[test]
    fn remap_flags_and_counts() {
        let mut flags = [9u8; 5];
        for (noremap, expected) in [
            (-1, [1, 1, 1, 1, 1]),
            (-2, [2, 2, 2, 2, 2]),
            (-3, [4, 0, 0, 0, 0]),
            (2, [1, 1, 0, 0, 0]),
            (0, [0, 0, 0, 0, 0]),
        ] {
            fill_remap_flags(&mut flags, noremap);
            assert_eq!(flags, expected);
        }
        assert_eq!(count_after_delete(10, 2, 3), 7);
        assert_eq!(count_after_delete(4, 2, 3), 2);
        assert_eq!(count_after_delete(2, 2, 3), 2);
        assert_eq!(next_change(-1), 1);
    }

    #[test]
    fn saved_typeahead_comes_back_with_its_change_count() {
        with(|keys| {
            keys.typeahead.append_typed(b"typed");
            keys.stuffed.append(b"stuffed");
        });
        let count = with(|keys| keys.typeahead.change_count());
        let saved = save_typeahead();
        with(|keys| {
            assert!(keys.typeahead.is_empty() && keys.nothing_stuffed());
            assert_ne!(keys.typeahead.change_count(), count);
            keys.start_script();
            keys.typeahead.append_typed(b"script");
            keys.end_script();
            assert!(keys.typeahead.is_empty());
        });
        restore_typeahead(saved);
        with(|keys| {
            assert_eq!(keys.typeahead.text(), b"typed");
            assert_eq!(keys.typeahead.change_count(), count);
            assert_eq!(keys.read_stuffed(true), b's');
        });
    }
}
