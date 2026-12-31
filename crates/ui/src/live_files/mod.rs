//! What another program writes to a file appears in its buffer at once, line by line.
//!
//! `docs/notes/v051-live-files.md` has the design. [`watch`] tells that a file may have changed, a worker looks at it
//! ([`look`]), the [`FileState`] says what to do, and [`apply`] changes the lines. Everything but the look runs on the
//! main thread, and nothing here is borrowed while the editor runs code of others.
#![forbid(unsafe_code)]

mod apply;
mod resolve;
mod show;
mod watch;

pub use resolve::{Choice, resolve};
pub use show::name as shown_name;

use crate::{
    event::loop_state,
    fileio::{self, timestamps},
    runtime_rs::uv::timer_once,
    storage::{
        change, large_file,
        live::{
            look::{self, Found, Look, Request, Stamp},
            state::{BufferNow, FileState, Shown, Step, Ticket},
            text::{Encoding, Facts, OwnedText, Reading, Text},
        },
        memline,
        text_view::BufferSnapshot,
        undo,
    },
    upcalls_l5_input::{
        reovim_upcall_l5i_buf_stuff_empty as stuff_empty,
        reovim_upcall_l5i_buf_typebuf_typed as typebuf_typed,
    },
    value::window,
};
use reovim_base::{
    buffer_store::BufferNumber,
    editor_globals as globals,
    live_files::{self, Event},
    live_state,
    text::FileFormat,
    typed_refs::{BufferTypeKind, LiveBuffer, buf, buffer_file_format},
    worker_pool::{CancelToken, Lane, pool},
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::CStr,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// The file of a buffer.
struct Live {
    path: Arc<Path>,
    state: FileState,
    /// The text that buffer and file last had in common. `None` for a long file.
    base: Option<Arc<Text>>,
    /// Whether the file had a line break behind its last line then.
    ends_with_newline: bool,
    /// The `changedtick` then.
    tick: i64,
    /// The lines are not those of the file: an autocommand of `BufReadPost` made others of them.
    is_transformed: bool,
    /// A reload made the buffer read-only, because the file could not be decoded. It ends with that version.
    is_damaged: bool,
    is_followed: bool,
    /// Ends the look that runs.
    look: CancelToken,
    /// A look that waits until the buffer can be changed.
    found: Option<(Ticket, i64, Look)>,
    waits: u32,
    /// The timer that counts: a later one or a look takes the place of the earlier one.
    timer: u64,
    /// The `changedtick` after the last change from outside.
    applied_tick: Option<i64>,
    /// When the system told of the change that is not in the buffer yet.
    told_at: Option<Instant>,
    /// What the last look during a conflict was about.
    compared: Option<(i64, bool, Option<Stamp>)>,
    is_comparing: bool,
    needs_undo_file: Option<Instant>,
    counts: Counts,
}

/// For `vim.rvim.live.status()`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counts {
    pub applied: u32,
    pub reloaded: u32,
    pub conflicts: u32,
    /// The lines were not those of the file after a change, and the whole file was read.
    pub repaired: u32,
    /// Microseconds from the event of the system to the changed lines, for the last change.
    pub last_us: u64,
}

thread_local! {
    static LIVE: RefCell<BTreeMap<i32, Live>> = const { RefCell::new(BTreeMap::new()) };
    /// Buffers that were read and whose files have no watch yet.
    static NEW: RefCell<Vec<BufferNumber>> = const { RefCell::new(Vec::new()) };
    static STARTED: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// After a read the editor has other things to do first.
const START_AFTER: u64 = 20;
const UNDO_FILE_AFTER: Duration = Duration::from_secs(1);
/// Times of files can be this coarse, so that two versions have the same one.
const FRESH: i64 = 2;

fn with_live<R>(number: BufferNumber, with: impl FnOnce(&mut Live) -> R) -> Option<R> {
    LIVE.with_borrow_mut(|all| all.get_mut(&number.into()).map(with))
}

fn now() -> u64 {
    let start = STARTED.get().unwrap_or_else(|| {
        let now = Instant::now();
        STARTED.set(Some(now));
        now
    });
    start.elapsed().as_millis() as u64
}

/// What the crates below tell: see [`Event`].
pub fn event(event: Event) -> Option<i32> {
    match event {
        Event::Read(number) => begin(number, false, false),
        Event::NewFile(number) => begin(number, false, true),
        Event::Written(number) => begin(number, true, false),
        Event::Unloading(number) => forget(number, true),
        Event::Check(number) => return check(number),
        Event::Exiting => write_undo_files(None),
    }
    None
}

/// The buffer and its file are in step: `is_written` if the editor wrote the file, `is_new` if there is none.
fn begin(number: BufferNumber, is_written: bool, is_new: bool) {
    let Some((buffer, path)) = number
        .get()
        .and_then(|buffer| Some((buffer, eligible(buffer)?)))
    else {
        return forget(number, false);
    };
    let ends_with_newline = if is_written {
        ends_when_written(buffer)
    } else {
        buffer.read(buf::EOL) != 0
    };
    let base = snapshot(buffer, ends_with_newline).map(Arc::new);
    let size = (!is_new).then(|| buffer.read(buf::ORIG_SIZE));
    let time = (buffer.read(buf::MTIME), buffer.read(buf::MTIME_NS));
    live_files::set_base_time(number, (!is_new).then_some(time));
    let is_known = with_live(number, |live| {
        live.look.cancel();
        live.state.end();
        if live.path != path {
            live.is_followed = false;
        }
        live.path = path.clone();
        live.state.moved(size);
        live.base = base.clone();
        live.ends_with_newline = ends_with_newline;
        live.tick = buffer.changedtick();
        live.is_transformed &= is_written;
        live.is_damaged = false;
        // Its result would be about the text before.
        live.found = None;
        live.applied_tick = None;
        live.is_followed
    });
    if is_known.is_none() {
        let live = Live {
            path,
            state: FileState::new(size),
            base,
            ends_with_newline,
            tick: buffer.changedtick(),
            is_transformed: false,
            is_damaged: false,
            is_followed: false,
            look: CancelToken::new(),
            found: None,
            waits: 0,
            timer: 0,
            applied_tick: None,
            told_at: None,
            compared: None,
            is_comparing: false,
            needs_undo_file: None,
            counts: Counts::default(),
        };
        LIVE.with_borrow_mut(|all| all.insert(number.into(), live));
    }
    show::update(number, Shown::Nothing);
    start_later(number);
}

fn forget(number: BufferNumber, is_unloading: bool) {
    if is_unloading {
        write_undo_files(Some(number));
    }
    let live = LIVE.with_borrow_mut(|all| all.remove(&number.into()));
    live_files::set_base_time(number, None);
    if let Some(live) = live {
        live.look.cancel();
        watch::stop(number.into());
        if live.state.shown() != Shown::Nothing {
            show::update(number, Shown::Nothing);
        }
    }
}

/// The path of the file, if its changes are to appear in `buffer`.
fn eligible(buffer: LiveBuffer<'_>) -> Option<Arc<Path>> {
    let auto = buffer.read(buf::AUTOREAD);
    let is_auto = if auto >= 0 {
        auto != 0
    } else {
        reovim_base::option_values::AUTOREAD.get()
    };
    let is_file = is_auto
        && buffer.is_loaded()
        && buffer.read(buf::TERMINAL).is_none()
        && buffer.has_type(BufferTypeKind::Normal);
    let name = is_file
        .then(|| buffer.read_cstr(buf::FULL_NAME))
        .flatten()?;
    let path = path_of(&name)?;
    path.is_absolute().then(|| path.into())
}

#[cfg(unix)]
fn path_of(name: &CStr) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    Some(std::ffi::OsStr::from_bytes(name.to_bytes()).into())
}

#[cfg(not(unix))]
fn path_of(name: &CStr) -> Option<PathBuf> {
    name.to_str().ok().map(PathBuf::from)
}

/// Whether `:w` puts a line break behind the last line.
fn ends_when_written(buffer: LiveBuffer<'_>) -> bool {
    buffer.read(buf::BINARY) == 0 && buffer.read(buf::FIXEOL) != 0
        || buffer.read(buf::EOL) != 0 && buffer.read(buf::NOEOL_LINE) != buffer.line_count()
}

fn facts_of(buffer: LiveBuffer<'_>, ends_with_newline: bool) -> Facts {
    let is_empty = buffer.has_no_lines();
    Facts {
        ends_with_newline: ends_with_newline || is_empty,
        has_bom: buffer.read(buf::BOM) != 0,
        is_empty,
    }
}

fn snapshot(buffer: LiveBuffer<'_>, ends_with_newline: bool) -> Option<Text> {
    let facts = facts_of(buffer, ends_with_newline);
    Some(Text::Snapshot(BufferSnapshot::of(buffer)?, facts))
}

/// The text of `buffer` for a worker. `None` if it cannot be read at the moment.
fn text_of(buffer: LiveBuffer<'_>, ends_with_newline: bool) -> Option<Text> {
    if large_file::is_active(buffer) {
        return Some(copy_of(buffer, facts_of(buffer, ends_with_newline)));
    }
    snapshot(buffer, ends_with_newline)
}

fn copy_of(buffer: LiveBuffer<'_>, facts: Facts) -> Text {
    let lines =
        (1..=buffer.line_count()).map(|line| memline::with_buf_line(buffer, line, <[u8]>::to_vec));
    Text::Owned(OwnedText::from_lines(lines, facts))
}

fn reading_of(buffer: LiveBuffer<'_>, is_transformed: bool) -> Reading {
    let encoding = buffer.read_cstr_bytes(buf::FILEENCODING);
    let encoding = match encoding.as_ref() {
        b"" | b"utf-8" => Encoding::Utf8,
        name if name.starts_with(b"ucs-") || name.starts_with(b"utf-") => Encoding::Wide,
        _ => Encoding::Other,
    };
    let formats = reovim_base::option_values::FILEFORMATS.read();
    let has = |letter| formats.to_bytes().contains(&letter);
    Reading {
        format: buffer_file_format(Some(buffer)),
        encoding,
        is_binary: is_transformed || buffer.read(buf::BINARY) != 0,
        detects_format: has(b'x') && has(b'd'),
    }
}

fn start_later(number: BufferNumber) {
    let is_first = NEW.with_borrow_mut(|new| {
        if !new.contains(&number) {
            new.push(number);
        }
        new.len() == 1
    });
    if is_first && timer_once(START_AFTER, || loop_state::queue(start)).is_err() {
        start();
    }
}

/// Watches the files that were read, and looks at those that changed since.
fn start() {
    for number in NEW.take() {
        let Some(buffer) = number.get() else {
            continue;
        };
        let Some(path) = eligible(buffer) else {
            forget(number, false);
            continue;
        };
        let stamp = look::stamp(&path).ok();
        let is_modified = undo::undo_buffer_changed(buffer);
        let is_as_read = is_as_known(buffer, stamp);
        let is_new = with_live(number, |live| {
            // Modified it would have been, had the user done it.
            live.is_transformed |= !is_modified
                && live.tick != buffer.changedtick()
                && live.base.as_ref().is_some_and(|base| {
                    snapshot(buffer, live.ends_with_newline)
                        .is_some_and(|text| !base.is_same(&text))
                });
            !core::mem::replace(&mut live.is_followed, true)
        });
        match is_new {
            None => continue,
            Some(true) => watch::follow(number.into(), &path, stamp),
            Some(false) => _ = watch::seen(number.into(), stamp),
        }
        let is_fresh = stamp.is_some_and(|stamp| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
            now.is_ok_and(|now| now.as_secs().cast_signed() - stamp.seconds < FRESH)
        });
        if !is_as_read || is_fresh || look::stamp(&path).ok() != stamp {
            touch(number);
        }
    }
}

/// Whether the file still has the times that the buffer knows.
fn is_as_known(buffer: LiveBuffer<'_>, stamp: Option<Stamp>) -> bool {
    let time = (buffer.read(buf::MTIME), buffer.read(buf::MTIME_NS));
    match stamp {
        None => matches!(time.0, 0 | -1),
        Some(stamp) => {
            time == (stamp.seconds, stamp.nanos)
                && buffer.read(buf::ORIG_SIZE) == stamp.size
                && buffer.read(buf::ORIG_MODE) == stamp.mode as i32
        }
    }
}

/// The system told of a change.
fn told(number: i32, at: Instant) {
    let number = BufferNumber::from(number);
    with_live(number, |live| _ = live.told_at.get_or_insert(at));
    touch(number);
}

/// Runs `touch` in `wait` milliseconds, unless something else happens before.
fn touch_in(number: BufferNumber, wait: u64) {
    after(number, wait, touch);
}

fn after(number: BufferNumber, wait: u64, call: fn(BufferNumber)) {
    let Some(turn) = with_live(number, |live| {
        live.timer += 1;
        live.timer
    }) else {
        return;
    };
    let run = move || {
        loop_state::queue(move || {
            if with_live(number, |live| live.timer == turn) == Some(true) {
                call(number);
            }
        });
    };
    if timer_once(wait, run).is_err() {
        call(number);
    }
}

/// The buffer and the path of its file, as long as changes are to appear in it. Else it is forgotten.
fn current(number: BufferNumber) -> Option<(LiveBuffer<'static>, Arc<Path>)> {
    let path = with_live(number, |live| live.path.clone())?;
    let buffer = number.get();
    if let Some(buffer) = buffer
        && eligible(buffer).is_some_and(|now| now == path)
    {
        return Some((buffer, path));
    }
    forget(number, false);
    None
}

/// The file may have changed: a worker looks at it.
fn touch(number: BufferNumber) {
    let Some((buffer, _)) = current(number) else {
        return;
    };
    if with_live(number, |live| live.state.touched()) != Some(true) {
        return;
    }
    // The editor writes this very file.
    if buffer.read(buf::SAVING) {
        return touch_in(number, 25);
    }
    let Some(request) = request(number, buffer) else {
        return touch_in(number, 25);
    };
    let tick = buffer.changedtick();
    let Some((ticket, token)) = with_live(number, |live| {
        live.timer += 1;
        live.found = None;
        live.look = CancelToken::new();
        (live.state.begin(), live.look.clone())
    }) else {
        return;
    };
    let work = move |_: &CancelToken| Look::at(&request);
    pool().submit(Lane::Interactive, &token, work, move |look| {
        loop_state::defer(move || {
            let look = look.unwrap_or_else(|_| {
                note(number, "the look at the file panicked");
                Look {
                    found: Found::Unreadable,
                    file: None,
                    changes: None,
                }
            });
            looked(number, ticket, tick, look);
        });
    });
}

fn request(number: BufferNumber, buffer: LiveBuffer<'_>) -> Option<Request> {
    let (path, base, ends, is_transformed) = with_live(number, |live| {
        (
            live.path.to_path_buf(),
            live.base.clone(),
            live.ends_with_newline,
            live.is_transformed,
        )
    })?;
    Some(Request {
        path,
        reading: reading_of(buffer, is_transformed),
        base,
        buffer: Arc::new(text_of(buffer, ends)?),
    })
}

fn looked(number: BufferNumber, ticket: Ticket, tick: i64, look: Look) {
    let is_current = with_live(number, |live| {
        // One that was cancelled when it was already on its way back here.
        if !live.state.is_looking() || live.look.is_cancelled() {
            return None;
        }
        live.found = Some((ticket, tick, look));
        live.waits = 0;
        Some(live.state.end())
    });
    let Some(Some(again)) = is_current else {
        return;
    };
    decide(number);
    if again {
        touch(number);
    }
}

/// Does what the last look asks for, as soon as the buffer can be changed.
fn decide(number: BufferNumber) {
    let Some((buffer, _)) = current(number) else {
        return;
    };
    if !is_quiet(buffer) {
        let waits = with_live(number, |live| {
            live.waits += 1;
            live.waits
        });
        return after(number, if waits < Some(40) { 25 } else { 100 }, decide);
    }
    step(number, buffer);
}

/// Whether the text can change now without surprise for a command that runs or that is typed.
fn is_quiet(buffer: LiveBuffer<'_>) -> bool {
    const COMMAND_LINE: i32 = 0x08;
    /// From here on the modes are no real ones: busy, a message that waits for a key, and so on.
    const OTHERS: i32 = 0x1000;
    let mode = live_state::mode_state();
    let is_current = is_current(buffer);
    is_free(buffer)
        && mode & COMMAND_LINE == 0
        && mode < OTHERS
        && !globals::finish_op()
        && globals::reg_executing() == 0
        && stuff_empty()
        && typebuf_typed() != 0
        && !(is_current && crate::popupmenu::reovim_pum_visible())
}

fn is_current(buffer: LiveBuffer<'_>) -> bool {
    live_state::current_buffer().is_some_and(|current| current.as_ptr() == buffer.as_ptr())
}

/// Whether nobody holds the text.
fn is_free(buffer: LiveBuffer<'_>) -> bool {
    live_state::textlock() == 0
        && globals::allbuf_lock() == 0
        && globals::autocmd_busy() == 0
        && globals::global_busy() == 0
        && buffer.read(buf::READ_LOCK) == 0
        && !buffer.read(buf::SAVING)
        && !timestamps::is_asking()
}

/// Asks the state about what was found, and does it. Whether something was done that `FileChangedShellPost` tells.
fn step(number: BufferNumber, buffer: LiveBuffer<'_>) -> bool {
    let Some((ticket, tick, look)) = with_live(number, |live| live.found.take()).flatten() else {
        return false;
    };
    // Its text is not compared, so the times have to say whether there is anything new.
    if let Found::Whole(stamp) | Found::Cut(stamp) | Found::OtherFormat(stamp) = look.found
        && is_as_known(buffer, Some(stamp))
        && with_live(number, |live| live.state.shown()) == Some(Shown::Nothing)
    {
        with_live(number, |live| live.told_at = None);
        return false;
    }
    let is_missed = stamp_of(look.found).is_some_and(|stamp| watch::seen(number.into(), stamp));
    let is_done = take_step(number, buffer, ticket, tick, look);
    if is_missed {
        touch(number);
    }
    is_done
}

/// The version of the file, `Some(None)` if it is gone, or `None` if that is not known.
fn stamp_of(found: Found) -> Option<Option<Stamp>> {
    match found {
        Found::Cut(stamp)
        | Found::Text(stamp, _)
        | Found::Reader(stamp)
        | Found::OtherFormat(stamp)
        | Found::Whole(stamp) => Some(Some(stamp)),
        Found::Missing => Some(None),
        Found::Unstable | Found::Unreadable | Found::Failed => None,
    }
}

fn take_step(
    number: BufferNumber,
    buffer: LiveBuffer<'_>,
    ticket: Ticket,
    tick: i64,
    look: Look,
) -> bool {
    let now_buffer = BufferNow {
        is_modified: undo::undo_buffer_changed(buffer),
        is_as_compared: buffer.changedtick() == tick,
    };
    let stamp_now = stamp_of(look.found).flatten();
    let Some((before, next, shown)) = with_live(number, |live| {
        let before = live.state.shown();
        let next = live.state.looked(ticket, look.found, now_buffer, now());
        live.compared = Some((tick, now_buffer.is_modified, stamp_now));
        (before, next, live.state.shown())
    }) else {
        return false;
    };
    if before != shown && shown == Shown::Nothing {
        show::update(number, shown);
    }
    match next {
        Step::Nothing => {
            with_live(number, |live| live.told_at = None);
            false
        }
        Step::LookIn(wait) => {
            touch_in(number, wait);
            false
        }
        Step::TakeStamp(stamp) => {
            take_times(number, stamp, true);
            with_live(number, |live| live.told_at = None);
            false
        }
        Step::Agree(stamp) => {
            agree(number, stamp, look.file);
            if now_buffer.is_modified {
                timestamps::fire_changed_shell_post(number);
            }
            now_buffer.is_modified
        }
        Step::Apply(stamp) => {
            let (Some(file), Some(changes)) = (look.file, look.changes) else {
                return reload(number, stamp, false);
            };
            let ends_insert = is_current(buffer) && live_state::mode_state() & 0x10 != 0;
            if ends_insert {
                crate::input::edit::arrow::end_insert_here();
                // It can format the text.
                if number
                    .get()
                    .is_none_or(|buffer| buffer.changedtick() != tick)
                {
                    touch_in(number, 0);
                    return false;
                }
            }
            let join = with_live(number, |live| live.applied_tick == Some(tick)) == Some(true);
            if apply::put(number, &file, &changes, join).is_err() {
                note(number, "a line could not be changed");
                return reload(number, stamp, false);
            }
            applied(number, stamp, file);
            true
        }
        Step::Read(stamp) => match read_as_editor(buffer, stamp) {
            ByEditor::Text(file) => {
                let base = with_live(number, |live| (live.base.clone(), live.ends_with_newline));
                let mine = |ends| Some((number.get()?, text_of(number.get()?, ends)?));
                let Some((base, (buffer, mine))) =
                    base.and_then(|(base, ends)| Some((base, mine(ends)?)))
                else {
                    touch_in(number, 25);
                    return false;
                };
                let look = Look::of_lines(stamp, file, base.as_deref(), &mine);
                take_step(number, buffer, ticket, buffer.changedtick(), look)
            }
            ByEditor::Changed => {
                touch_in(number, 20);
                false
            }
            ByEditor::Damaged => {
                let found = Found::OtherFormat(stamp);
                let look = Look {
                    found,
                    file: None,
                    changes: None,
                };
                take_step(number, buffer, ticket, tick, look)
            }
        },
        Step::Reload { stamp, detect } => reload(number, stamp, detect),
        Step::Show { stamp } => {
            with_live(number, |live| live.told_at = None);
            show_conflict(number, stamp, shown)
        }
    }
}

enum ByEditor {
    Text(Text),
    /// The file was written meanwhile.
    Changed,
    /// Not all of it can be read with the encoding of the buffer.
    Damaged,
}

/// The lines of the file as the reader of the editor makes them.
fn read_as_editor(buffer: LiveBuffer<'_>, stamp: Stamp) -> ByEditor {
    let path = eligible(buffer);
    let is_still = || {
        path.as_deref()
            .is_some_and(|path| look::stamp(path).ok() == Some(stamp))
    };
    if !is_still() {
        return ByEditor::Changed;
    }
    let read = window::with_file_as_read(buffer, |file| {
        let is_damaged = file.read(buf::READONLY) != 0 && stamp.mode & 0o200 != 0;
        let facts = facts_of(file, file.read(buf::EOL) != 0);
        (!is_damaged).then(|| copy_of(file, facts))
    });
    match read {
        _ if !is_still() => ByEditor::Changed,
        Some(Some(text)) => ByEditor::Text(text),
        Some(None) => ByEditor::Damaged,
        None => ByEditor::Changed,
    }
}

/// The times of the version whose text the buffer has, or with `is_base` false only knows of.
fn take_times(number: BufferNumber, stamp: Stamp, is_base: bool) {
    let Some(mut buffer) = number.get_mut() else {
        return;
    };
    let old_mode = buffer.read(buf::ORIG_MODE);
    fileio::store_buffer_metadata(
        &mut buffer,
        stamp.seconds,
        stamp.nanos,
        stamp.size,
        stamp.mode.into(),
    );
    if !is_base {
        return;
    }
    buffer.write(buf::MTIME_READ, stamp.seconds);
    buffer.write(buf::MTIME_READ_NS, stamp.nanos);
    live_files::set_base_time(number, Some((stamp.seconds, stamp.nanos)));
    const NEW_FILE: i32 = 0x10 | 0x20;
    let flags = buffer.read(buf::FLAGS);
    buffer.write(buf::FLAGS, flags & !NEW_FILE);
    if old_mode != 0 && old_mode != stamp.mode as i32 && !globals::readonlymode() {
        let is_writable = buffer
            .read_cstr(buf::FULL_NAME)
            .is_some_and(|name| crate::filesystem::file_is_writable(&name));
        let is_still = with_live(number, |live| look::stamp(&live.path).ok() == Some(stamp));
        if is_writable || is_still == Some(true) {
            buffer.write(buf::READONLY, i32::from(!is_writable));
        } else {
            // It was replaced just now, and the next look asks again.
            buffer.write(buf::ORIG_MODE, old_mode);
        }
    }
}

/// The buffer has the text of `file` now: that is the new base, and the buffer is not modified.
fn agree(number: BufferNumber, stamp: Stamp, file: Option<Arc<Text>>) {
    let Some(mut buffer) = number.get_mut() else {
        return;
    };
    if let Some(file) = &file {
        apply::take_facts(&mut buffer, file);
    }
    if undo::undo_buffer_changed(buffer.as_ref()) {
        change::reovim_change_unchanged(buffer.as_ref(), true, true);
        undo::reovim_undo_unchanged(&mut buffer);
    }
    move_base(number, stamp, file);
}

fn move_base(number: BufferNumber, stamp: Stamp, file: Option<Arc<Text>>) {
    end_damage(number);
    take_times(number, stamp, true);
    let ends = file.as_ref().map(|file| file.facts().ends_with_newline);
    with_live(number, |live| {
        live.state.moved(Some(stamp.size));
        live.ends_with_newline = ends.unwrap_or(live.ends_with_newline);
        // The file of a long text is not kept.
        let is_short = stamp.size < large_file::DEFAULT_LARGE_FILE_THRESHOLD;
        live.base = file.filter(|_| is_short);
        live.told_at = None;
    });
    show::update(number, Shown::Nothing);
}

/// The version that made the buffer read-only is gone.
fn end_damage(number: BufferNumber) {
    let is_damaged = with_live(number, |live| core::mem::take(&mut live.is_damaged));
    if is_damaged == Some(true)
        && let Some(mut buffer) = number.get_mut()
    {
        buffer.write(buf::READONLY, 0);
    }
}

/// The lines were changed to those of `file`.
fn applied(number: BufferNumber, stamp: Stamp, file: Arc<Text>) {
    let Some(mut buffer) = number.get_mut() else {
        return;
    };
    apply::take_facts(&mut buffer, &file);
    window::host::memline_timestamp(&mut buffer);
    change::reovim_change_unchanged(buffer.as_ref(), true, true);
    undo::reovim_undo_unchanged(&mut buffer);
    let tick = buffer.as_ref().changedtick();
    with_live(number, |live| {
        live.applied_tick = Some(tick);
        live.counts.applied += 1;
        if let Some(told) = live.told_at.take() {
            live.counts.last_us = told.elapsed().as_micros() as u64;
        }
    });
    move_base(number, stamp, Some(file.clone()));
    write_undo_file_later(number);
    check_text(number, tick, stamp, file);
    timestamps::fire_changed_shell_post(number);
}

/// Compares the lines with those of the file once more, in a worker.
fn check_text(number: BufferNumber, tick: i64, stamp: Stamp, file: Arc<Text>) {
    let ends = file.facts().ends_with_newline;
    let Some(text) = number.get().and_then(|buffer| text_of(buffer, ends)) else {
        return;
    };
    let work = move |_: &CancelToken| text.difference(&file);
    pool().submit(Lane::Interactive, &CancelToken::new(), work, move |found| {
        let what = match found {
            Ok(None) => return,
            Ok(Some(difference)) => difference,
            Err(_) => "the comparison panicked".into(),
        };
        loop_state::defer(move || repair(number, tick, stamp, &what));
    });
}

fn repair(number: BufferNumber, tick: i64, stamp: Stamp, what: &str) {
    let Some((buffer, _)) = current(number) else {
        return;
    };
    // What came after that has another look, or is the user's.
    if buffer.changedtick() != tick {
        return;
    }
    if !is_quiet(buffer) {
        let again = what.to_owned();
        if timer_once(25, move || {
            loop_state::queue(move || repair(number, tick, stamp, &again))
        })
        .is_err()
        {
            note(
                number,
                "the text is not that of the file, and it could not be read again",
            );
        }
        return;
    }
    note(
        number,
        &format!("not the text of the file after a change, it is read again: {what}"),
    );
    with_live(number, |live| live.counts.repaired += 1);
    reload(number, stamp, false);
}

/// Reads the whole file with the reader of the editor. The undo history stays.
fn reload(number: BufferNumber, stamp: Stamp, detect: bool) -> bool {
    let Some(buffer) = number.get() else {
        return false;
    };
    let old_mode = buffer.read(buf::ORIG_MODE);
    end_damage(number);
    let was_readonly = buffer.read(buf::READONLY) != 0;
    take_times(number, stamp, false);
    fileio::reload_buffer(buffer, old_mode, detect, true);
    let is_readonly = number
        .get()
        .is_some_and(|buffer| buffer.read(buf::READONLY) != 0);
    with_live(number, |live| {
        live.is_damaged = !was_readonly && is_readonly && stamp.mode & 0o200 != 0;
        live.counts.reloaded += 1;
        live.applied_tick = None;
        if let Some(told) = live.told_at.take() {
            live.counts.last_us = told.elapsed().as_micros() as u64;
        }
    });
    if !number.is_live() {
        return true;
    }
    show::update(number, Shown::Nothing);
    write_undo_file_later(number);
    timestamps::fire_changed_shell_post(number);
    true
}

/// The buffer stays, and the user is told. An autocommand of `FileChangedShell` can say something else.
fn show_conflict(number: BufferNumber, stamp: Option<Stamp>, shown: Shown) -> bool {
    match stamp {
        // The file is known now, but it is not what the buffer comes from: `:w` asks.
        Some(stamp) => take_times(number, stamp, false),
        None => {
            if let Some(mut buffer) = number.get_mut() {
                buffer.write(buf::MTIME, -1);
                buffer.write(buf::ORIG_SIZE, 0);
                buffer.write(buf::ORIG_MODE, 0);
            }
        }
    }
    with_live(number, |live| live.counts.conflicts += 1);
    let reason = if shown == Shown::Gone {
        c"deleted"
    } else {
        c"conflict"
    };
    let choice = timestamps::fire_changed_shell(number, reason);
    if !number.is_live() {
        return true;
    }
    match (choice.as_deref().map(CStr::to_bytes), stamp) {
        (Some(b"reload"), Some(stamp)) => return reload(number, stamp, false),
        (Some(b"edit"), Some(stamp)) => return reload(number, stamp, true),
        (None | Some(b"ask"), _) => {
            show::update(number, shown);
            show::tell(number, shown);
        }
        // The autocommand did what is to be done, and says nothing about the rest.
        _ => show::update(number, shown),
    }
    compare_in_a_while(number);
    timestamps::fire_changed_shell_post(number);
    true
}

/// As long as something is shown, an edit or an undo can end it, and nobody tells of these.
fn compare_in_a_while(number: BufferNumber) {
    let wait = with_live(number, |live| {
        let wait = match live.state.shown() {
            _ if live.is_comparing => None,
            Shown::Nothing => None,
            Shown::Conflict => Some(250),
            Shown::Gone => Some(150),
        };
        live.is_comparing |= wait.is_some();
        wait
    });
    let Some(wait) = wait.flatten() else {
        return;
    };
    let compare = move || {
        loop_state::queue(move || {
            with_live(number, |live| live.is_comparing = false);
            let Some((buffer, path)) = current(number) else {
                return;
            };
            if with_live(number, |live| live.state.shown()) == Some(Shown::Nothing) {
                return;
            }
            let compared = (
                buffer.changedtick(),
                undo::undo_buffer_changed(buffer),
                look::stamp(&path).ok(),
            );
            let is_other = with_live(number, |live| live.compared != Some(compared));
            if is_other == Some(true) {
                touch(number);
            }
            compare_in_a_while(number);
        });
    };
    if timer_once(wait, compare).is_err() {
        with_live(number, |live| live.is_comparing = false);
    }
}

/// `:checktime` and the moments when nvim compares the times. `None` if nvim's own way has to do it.
fn check(number: BufferNumber) -> Option<i32> {
    let (buffer, path) = current(number)?;
    let stamp = look::stamp(&path).ok();
    let is_waiting = with_live(number, |live| {
        live.state.is_looking() || live.state.is_in_doubt() || live.found.is_some()
    })?;
    if is_as_known(buffer, stamp) && !is_waiting {
        return Some(0);
    }
    if !is_free(buffer) {
        touch(number);
        return Some(0);
    }
    let Some(request) = request(number, buffer) else {
        touch_in(number, 25);
        return Some(0);
    };
    let (ticket, tick) = with_live(number, |live| {
        live.look.cancel();
        live.state.end();
        (live.state.begin(), buffer.changedtick())
    })?;
    let look = Look::at(&request);
    let is_nvims = matches!(look.found, Found::Unreadable);
    with_live(number, |live| {
        live.state.end();
        live.found = (!is_nvims).then_some((ticket, tick, look));
    });
    if is_nvims {
        return None;
    }
    Some(i32::from(step(number, buffer)))
}

fn write_undo_file_later(number: BufferNumber) {
    let is_first = with_live(number, |live| {
        live.needs_undo_file.replace(Instant::now()).is_none()
    });
    if is_first == Some(true) {
        write_undo_file_after(UNDO_FILE_AFTER, number);
    }
}

fn write_undo_file_after(wait: Duration, number: BufferNumber) {
    let write = move || {
        let since = with_live(number, |live| live.needs_undo_file).flatten();
        let left = since.map(|since| UNDO_FILE_AFTER.saturating_sub(since.elapsed()));
        match left {
            None => {}
            Some(left) if left.is_zero() => write_undo_files(Some(number)),
            Some(left) => write_undo_file_after(left, number),
        }
    };
    let wait = wait.as_millis() as u64 + 1;
    let _ = timer_once(wait, move || loop_state::queue(write));
}

/// Writes the undo files that wait: of all buffers, or of one.
fn write_undo_files(only: Option<BufferNumber>) {
    let waiting: Vec<i32> = LIVE.with_borrow_mut(|all| {
        (all.iter_mut())
            .filter(|(number, _)| only.is_none_or(|only| i32::from(only) == **number))
            .filter_map(|(&number, live)| live.needs_undo_file.take().map(|_| number))
            .collect()
    });
    for number in waiting {
        let buffer = BufferNumber::from(number).get();
        // The undo file belongs to the text of the file: with own edits `:w` writes it.
        if let Some(buffer) = buffer.filter(|buffer| !undo::undo_buffer_changed(*buffer)) {
            timestamps::write_undo_file(buffer);
        }
    }
}

fn note(number: BufferNumber, what: &str) {
    const WARN: i32 = 3;
    let text = format!("buffer {}: {what}", i32::from(number));
    crate::logging::log_bytes(WARN, c"live_files", 0, text.as_bytes());
}

pub struct Status {
    pub shown: Shown,
    pub counts: Counts,
    /// Nothing is under way: no look, no version that may be half written, no change that waits.
    pub is_settled: bool,
    pub has_base: bool,
    pub version: Option<String>,
}

pub fn status(number: BufferNumber) -> Option<Status> {
    with_live(number, |live| Status {
        shown: live.state.shown(),
        counts: live.counts,
        is_settled: !(live.state.is_looking() || live.state.is_in_doubt() || live.found.is_some()),
        has_base: live.base.is_some(),
        version: watch::describe(number.into()),
    })
}
