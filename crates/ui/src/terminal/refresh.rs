//! Schedule terminal damage and synchronize window dimensions, cursors and scrollback.
use super::{
    cells::{
        reovim_terminal_refresh_screen, reovim_terminal_refresh_scrollback,
        reovim_terminal_row_to_linenr,
    },
    record::TermData,
    requests::MainWork,
    retired::{SHAPE_BLOCK, SHAPE_HOR, SHAPE_IDX_TERM, SHAPE_VER},
    *,
};
use crate::{
    autocmd::context::is_aucmd_win,
    cursor::{
        shape::Entry,
        viewport::{col_off, scroll::curs_columns, set_topline},
    },
    event::{
        multiqueue as q,
        runtime::{LOOP_EVENTS, TIME_EVENTS},
        watchers::{time_watcher_close, time_watcher_init, time_watcher_start, time_watcher_stop},
    },
    screen::redraw_buf_line_later,
    ui::{ui_busy_start, ui_busy_stop, ui_mode_info_set},
    value::{mbyte::direct::mb_check_adjust_col, window::host},
};
use reovim_base::buffer_marks::BufferMark;
use reovim_base::{
    Position,
    buffer_store::BufferNumber,
    typed_refs::{LiveBuffer, LiveFMarkMut, LiveWinInfoMut, buf, fmark, win, wininfo},
};
use std::cell::{Cell, RefCell, UnsafeCell};
use std::collections::VecDeque;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::Instant;

thread_local! {
    /// The libuv timer of the refresh, in the C layout of `TimeWatcher`.
    static REFRESH_TIMER: UnsafeCell<[u64; 32]> = const { UnsafeCell::new([0; 32]) };
    /// The child of the main queue that holds the events of the timer.
    static TIMER_EVENTS: Cell<*mut Queue> = const { Cell::new(ptr::null_mut()) };
    /// The buffers of the [`run_state_change`] events in that queue, in the same order.
    static STATE_CHANGES: RefCell<VecDeque<i32>> = const { RefCell::new(VecDeque::new()) };
}

fn timer() -> *mut c_void {
    REFRESH_TIMER.with(|timer| timer.get().cast())
}

/// The two queues that terminals put events in.
#[derive(Clone, Copy)]
pub(super) enum EventQueue {
    Main,
    /// The child of the main queue that [`reovim_terminal_check_refresh`] empties.
    Timer,
}

fn main_events() -> *mut Queue {
    // SAFETY: the main loop is a static whose queue is set before a terminal exists.
    unsafe { MAIN_LOOP.byte_add(LOOP_EVENTS).cast::<*mut Queue>().read() }
}

/// Queues `handler`, which finds its data itself.
pub(super) fn put_event(queue: EventQueue, handler: extern "C" fn(*mut *mut c_void)) {
    let queue = match queue {
        EventQueue::Main => main_events(),
        EventQueue::Timer => TIMER_EVENTS.get(),
    };
    let event = Event {
        handler: Some(handler),
        argv: [ptr::null_mut(); 10],
    };
    // SAFETY: both queues live from startup to teardown.
    unsafe { reovim_multiqueue_put_event(queue, event) };
}

/// Changes the `shape_table` entry of terminal mode.
pub(super) fn with_shape<R>(access: impl FnOnce(&mut Entry) -> R) -> R {
    // SAFETY: the table is used on the main thread only, and `access` runs no editor code.
    let table = unsafe { &mut *shape_table.get() };
    access(&mut table[SHAPE_IDX_TERM])
}

/// Runs `visit` on what each window that showed `buffer` remembers of it.
pub(super) fn for_each_info(buffer: LiveBuffer<'_>, mut visit: impl FnMut(LiveWinInfoMut<'_>)) {
    let count = buffer.read(buf::INFOS_SIZE);
    let items = buffer.read(buf::INFOS_ITEMS).cast::<*mut c_void>();
    for index in 0..count {
        // SAFETY: the array holds `count` pointers to live entries, or null.
        let info = unsafe { LiveWinInfoMut::from_raw(*items.add(index)) };
        info.into_iter().for_each(&mut visit);
    }
}

const REFRESH_DELAY_MS: u64 = 10;
static REFRESH_PENDING: AtomicBool = AtomicBool::new(false);
/// Number of consecutive damage flushes allowed at `0 ms` after an idle period
/// (`>= REFRESH_DELAY_MS`). Allows multi-chunk shell startup sequences (e.g. macOS zsh
/// `PROMPT_SP` marker/padding/CR followed immediately by the prompt) to flush immediately while
/// still coalescing sustained output bursts to at most 100 Hz (`REFRESH_DELAY_MS`).
const LEADING_EDGE_BURST_BUDGET: u8 = 4;

/// Monotonic millisecond timestamp (1-based; 0 means "never refreshed") of the most recent
/// `reovim_terminal_refresh_timer_cb` pass that flushed actual screen damage.
static LAST_DAMAGE_REFRESH_MS: AtomicU64 = AtomicU64::new(0);
/// Consecutive damage flushes performed within the current active burst window (`< REFRESH_DELAY_MS`).
static LEADING_EDGE_BURST_COUNT: AtomicU8 = AtomicU8::new(0);
/// `true` when the currently armed `refresh_timer` was started for non-damage work (cursor/resize)
/// with the full `REFRESH_DELAY_MS` delay, so incoming leading-edge screen damage can promote it
/// to `0 ms`.
static WAITING_ON_NON_DAMAGE: AtomicBool = AtomicBool::new(false);

fn monotonic_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let base = *EPOCH.get_or_init(Instant::now);
    // +1 so 0 remains reserved as the "never refreshed" sentinel.
    base.elapsed().as_millis().min(u128::from(u64::MAX - 1)) as u64 + 1
}

/// Leading-edge coalescing delay for PTY screen damage: flush immediately (`0 ms`) for up to
/// `LEADING_EDGE_BURST_BUDGET` chunks after an idle period (`>= REFRESH_DELAY_MS`, covering
/// initial shell prompts including zsh `PROMPT_SP` and interactive keystrokes), then coalesce
/// sustained bursts to at most 100 Hz (`REFRESH_DELAY_MS`).
fn leading_edge_refresh_delay_ms(now_ms: u64, last_ms: u64, burst_count: u8) -> u64 {
    if last_ms == 0 {
        return 0;
    }
    let elapsed = now_ms.saturating_sub(last_ms);
    if elapsed >= REFRESH_DELAY_MS || burst_count < LEADING_EDGE_BURST_BUDGET {
        return 0;
    }
    REFRESH_DELAY_MS.saturating_sub(elapsed)
}

/// Computes the updated `(last_ms, burst_count)` after a damage flush at `now_ms`.
fn next_damage_burst_state(now_ms: u64, last_ms: u64, burst_count: u8) -> (u64, u8) {
    let next_count = if last_ms == 0 || now_ms.saturating_sub(last_ms) >= REFRESH_DELAY_MS {
        1
    } else {
        burst_count.saturating_add(1).min(LEADING_EDGE_BURST_BUDGET)
    };
    (now_ms, next_count)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TimerAction {
    Start(u64),
    PromoteImmediate,
}

/// Decides whether the coalescing timer needs to start or be promoted to `0 ms`, returning
/// `(action, next_pending, next_waiting_on_non_damage)`.
fn decide_refresh_timer_action(
    pending: bool,
    waiting_on_non_damage: bool,
    is_damage: bool,
    now_ms: u64,
    last_damage_ms: u64,
    burst_count: u8,
) -> (Option<TimerAction>, bool, bool) {
    if !pending {
        let delay = if is_damage {
            leading_edge_refresh_delay_ms(now_ms, last_damage_ms, burst_count)
        } else {
            REFRESH_DELAY_MS
        };
        return (
            Some(TimerAction::Start(delay)),
            true,
            !is_damage && delay > 0,
        );
    }
    if is_damage
        && waiting_on_non_damage
        && leading_edge_refresh_delay_ms(now_ms, last_damage_ms, burst_count) == 0
    {
        return (Some(TimerAction::PromoteImmediate), true, false);
    }
    (None, pending, waiting_on_non_damage)
}

fn bump_fmark_line(mut mark: LiveFMarkMut<'_>, n: i32, added: i32) {
    let mut pos = mark.as_ref().read(fmark::POSITION);
    if n == pos.line + added {
        pos.line = n;
        mark.write(fmark::POSITION, pos);
    }
}

pub(crate) fn reovim_terminal_init() {
    let timer = timer();
    // SAFETY: the main queue is a root queue and outlives its child.
    let events = unsafe { q::reovim_multiqueue_new_child(main_events()) };
    TIMER_EVENTS.set(events);
    // SAFETY: called once at startup; the timer block is as large as a `TimeWatcher`.
    unsafe {
        time_watcher_init(MAIN_LOOP.cast(), timer, ptr::null_mut());
        timer
            .byte_add(TIME_EVENTS)
            .cast::<*mut Queue>()
            .write(events);
    }
}
pub(crate) fn reovim_terminal_teardown() {
    // SAFETY: called once at exit, after `reovim_terminal_init`.
    unsafe {
        time_watcher_stop(timer());
        q::reovim_multiqueue_free(TIMER_EVENTS.get());
        time_watcher_close(timer(), None);
    }
    record::clear_dirty();
}
fn start_timer(delay: u64) {
    // SAFETY: the timer was initialized at startup.
    unsafe { time_watcher_start(timer(), reovim_terminal_refresh_timer_cb, delay, 0) };
}
pub(super) fn reovim_terminal_invalidate_terminal(term: &TermData, start: i32, end: i32) {
    let is_damage = start >= 0 && end > start;
    if start != -1 && end != -1 {
        term.set_invalid(
            term.invalid_start.get().min(start),
            term.invalid_end.get().max(end),
        );
    }
    if term.synchronized_output.get() {
        return;
    }
    term.mark_dirty();
    let (action, next_pending, next_waiting) = decide_refresh_timer_action(
        REFRESH_PENDING.load(Ordering::Relaxed),
        WAITING_ON_NON_DAMAGE.load(Ordering::Relaxed),
        is_damage,
        monotonic_ms(),
        LAST_DAMAGE_REFRESH_MS.load(Ordering::Relaxed),
        LEADING_EDGE_BURST_COUNT.load(Ordering::Relaxed),
    );
    REFRESH_PENDING.store(next_pending, Ordering::Relaxed);
    WAITING_ON_NON_DAMAGE.store(next_waiting, Ordering::Relaxed);
    match action {
        Some(TimerAction::Start(delay)) => start_timer(delay),
        Some(TimerAction::PromoteImmediate) => {
            // SAFETY: as in `start_timer`.
            unsafe { time_watcher_stop(timer()) };
            start_timer(0);
        }
        None => {}
    }
}
pub(super) fn reovim_term_movecursor(term: &TermData, row: i32, col: i32) {
    term.update_cursor(|cursor| (cursor.row, cursor.col) = (row, col));
    reovim_terminal_invalidate_terminal(term, -1, -1);
}
pub fn reovim_terminal_check_refresh() {
    // SAFETY: the queue was made at startup.
    unsafe { q::reovim_multiqueue_process_events(TIMER_EVENTS.get()) };
}
/// [`reovim_terminal_refresh_terminal`] without autocommands.
pub(super) fn refresh_silently(term: &TermData) {
    block_autocmds();
    reovim_terminal_refresh_terminal(term);
    unblock_autocmds();
}
unsafe extern "C" fn reovim_terminal_refresh_timer_cb(_timer: *mut c_void, _data: *mut c_void) {
    REFRESH_PENDING.store(false, Ordering::Relaxed);
    WAITING_ON_NON_DAMAGE.store(false, Ordering::Relaxed);
    let mut flushed_damage = false;
    if reovim_base::editor_globals::exiting() {
        return;
    }
    block_autocmds();
    // Buffer callbacks may deliver new damage while this batch is refreshing.
    for term in record::take_dirty() {
        if !term.synchronized_output.get() {
            flushed_damage |= term.invalid_start.get() < term.invalid_end.get();
            reovim_terminal_refresh_terminal(&term);
        }
    }
    unblock_autocmds();
    if flushed_damage {
        let (next_ms, next_count) = next_damage_burst_state(
            monotonic_ms(),
            LAST_DAMAGE_REFRESH_MS.load(Ordering::Relaxed),
            LEADING_EDGE_BURST_COUNT.load(Ordering::Relaxed),
        );
        LAST_DAMAGE_REFRESH_MS.store(next_ms, Ordering::Relaxed);
        LEADING_EDGE_BURST_COUNT.store(next_count, Ordering::Relaxed);
    }
}
/// Refreshes the terminal of buffer `buf_handle` at the end of a synchronized update.
pub(super) fn flush_sync(buf_handle: i32) {
    if reovim_base::editor_globals::exiting() {
        return;
    }
    if let Some(buffer) = BufferNumber::from(buf_handle).get()
        && let Some(term) = record::find(buffer.read(buf::TERMINAL))
    {
        refresh_silently(&term);
    }
}
extern "C" fn run_state_change(_argv: *mut *mut c_void) {
    let buf_handle = STATE_CHANGES.with_borrow_mut(VecDeque::pop_front);
    if let Some(buffer) = BufferNumber::from(buf_handle.unwrap_or(0)).get()
        && !buffer.read(buf::TERMINAL).is_null()
    {
        // SAFETY: `buffer` is a live buffer on the main thread.
        unsafe { redraw_buf_line_later(buffer.as_ptr(), buffer.line_count(), false) };
    }
}
pub(crate) fn reovim_terminal_set_state(term: Terminal, suspended: bool) {
    if let Some(term) = record::find(term) {
        set_suspended(&term, suspended);
    }
}
pub(super) fn set_suspended(term: &TermData, suspended: bool) {
    if term.suspended.replace(suspended) != suspended {
        STATE_CHANGES.with_borrow_mut(|changes| changes.push_back(term.buf_handle.get()));
        put_event(EventQueue::Timer, run_state_change);
    }
}
pub fn reovim_terminal_check_size(term: Terminal) {
    if let Some(term) = record::find(term) {
        check_size(&term);
    }
}
/// Fits the terminal to the largest window that shows it.
pub(super) fn check_size(term: &TermData) {
    if !term.running() {
        return;
    }
    let Some((curh, curw)) = emulator::size(term) else {
        return;
    };
    let (mut w, mut height) = (0u16, 0u16);
    reovim_base::live_state::all_windows().for_each(|win| {
        if !is_aucmd_win(win.as_ptr())
            && let Some(buf) = win.buffer()
            && buf.read(buf::TERMINAL) == term.handle()
        {
            let avail_w = (win.view_width() - col_off(win)).max(0) as u16;
            w = w.max(avail_w);
            height = i32::from(height).max(win.view_height()) as u16;
        }
    });
    if w == 0 || height == 0 || (curw == i32::from(w) && curh == i32::from(height)) {
        return;
    }
    emulator::with(term, |vt, host| {
        vt.set_size(i32::from(height), i32::from(w), host);
        vt.screen.flush_damage(host);
    });
    term.pending_resize.set(true);
    reovim_terminal_invalidate_terminal(term, -1, -1);
}
fn reovim_terminal_refresh_size(term: &TermData) -> bool {
    if !term.pending_resize.get() || !term.running() {
        return false;
    }
    term.pending_resize.set(false);
    let (height, width) = emulator::size(term).unwrap_or_default();
    term.set_invalid(0, height);
    term.resize_job(width as u16, height as u16);
    true
}
/// Puts the cursor of the current window, which shows `term`, where the terminal has it.
pub(super) fn reovim_terminal_check_cursor(term: &TermData) {
    let Some(curbuf) = host::curbuf_live() else {
        return;
    };
    let Some(mut curwin) = host::curwin_live_mut() else {
        return;
    };
    let n = curbuf.line_count();
    let cursor = term.cursor.get();
    let mut pos = curwin.as_ref().read(win::CURSOR);
    pos.line = n.min(reovim_terminal_row_to_linenr(term, cursor.row));
    curwin.write(win::CURSOR, pos);
    let top = (n - curwin.as_ref().view_height() + 1).max(1);
    if top != curwin.as_ref().topline() {
        set_topline(curwin.as_ref(), top);
    }
    let in_terminal_mode = in_terminal_mode();
    if term.suspended.get() && in_terminal_mode {
        curwin.write(
            win::CURSOR,
            Position {
                line: n,
                col: 0,
                extra: 0,
            },
        );
    } else {
        let off = if in_terminal_mode {
            0
        } else if curwin.as_ref().read(win::RIGHTLEFT) != 0 {
            1
        } else {
            -1
        };
        crate::cursor::reovim_coladvance(curwin.as_ref(), (cursor.col + off).max(0));
    }
}
pub(super) fn reovim_terminal_adjust_topline_cursor(
    term: &TermData,
    buffer: LiveBuffer<'_>,
    added: i32,
) {
    let n = buffer.line_count();
    for mut win in buffer.windows_mut() {
        if host::curwin_live().is_some_and(|cw| cw.raw() == win.raw())
            && reovim_terminal_is_focused(term)
        {
            reovim_terminal_check_cursor(term);
        } else {
            let mut pos = win.as_ref().read(win::CURSOR);
            if n == pos.line + added {
                pos.line = n;
                win.write(win::CURSOR, pos);
                let top = (n - win.as_ref().view_height() + 1).max(1);
                set_topline(win.as_ref(), top);
            } else {
                pos.line = pos.line.min(n);
                win.write(win::CURSOR, pos);
            }
            // SAFETY: `win` is a live window on the main thread.
            unsafe { mb_check_adjust_col(win.as_ptr()) };
        }
    }
    if let Some(mut buffer) = BufferNumber::of(buffer).get_mut() {
        buffer.with_marks(|marks| {
            let last_cursor = marks.position_mut(BufferMark::LAST_CURSOR);
            if n == last_cursor.line + added {
                last_cursor.line = n;
            }
        });
    }
    for_each_info(buffer, |info| {
        // SAFETY: the mark is a part of the live entry.
        if let Some(mark) = unsafe { LiveFMarkMut::from_raw(info.field_ptr(wininfo::MARK)) } {
            bump_fmark_line(mark, n, added);
        }
    });
}
pub(super) fn reovim_terminal_refresh_terminal(term: &TermData) {
    let number = BufferNumber::from(term.buf_handle.get());
    let Some(mut buffer) = number.get_mut() else {
        return;
    };
    if emulator::busy(term) {
        // Reached from editor code run by an emulator callback: retry later.
        reovim_terminal_invalidate_terminal(term, -1, -1);
        return;
    }
    let n = buffer.as_ref().line_count();
    let resized = reovim_terminal_refresh_size(term);
    reovim_terminal_refresh_scrollback(term, &mut buffer);
    reovim_terminal_refresh_screen(term, &mut buffer);
    let buffer = buffer.as_ref();
    reovim_terminal_adjust_topline_cursor(term, buffer, buffer.line_count() - n);
    if resized {
        for mut win in buffer.windows_mut() {
            if win.as_ref().leftcol() != 0 {
                win.write(win::LEFTCOL, 0i32);
                curs_columns(win.as_ref(), true);
            }
        }
    }
    for request in term.pending_requests.take() {
        requests::post(MainWork::Request(request));
    }
}
/// Shows the cursor of the terminal as the job wants it. `visible` is what the UI has now.
pub(super) fn reovim_terminal_refresh_cursor(term: &TermData, visible: &mut bool) {
    if !reovim_terminal_is_focused(term) {
        return;
    }
    let cursor = term.cursor.get();
    if *visible != cursor.visible {
        *visible = cursor.visible;
        if cursor.visible {
            ui_busy_stop();
        } else {
            ui_busy_start();
        }
    }
    if !term.pending_cursor.replace(false) {
        return;
    }
    with_shape(|entry| {
        let blink = if cursor.blink { 500 } else { 0 };
        entry.blinkon = blink;
        entry.blinkoff = blink;
        match cursor.shape {
            1 => entry.shape = SHAPE_BLOCK,
            2 => {
                entry.shape = SHAPE_HOR;
                entry.percentage = 20;
            }
            3 => {
                entry.shape = SHAPE_VER;
                entry.percentage = 25;
            }
            _ => {}
        }
    });
    ui_mode_info_set();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leading_edge_delay_flushes_idle_immediately_and_coalesces_bursts() {
        // Initial damage and multi-chunk startup sequence (up to LEADING_EDGE_BURST_BUDGET)
        // flush at 0 ms.
        let mut last = 0;
        let mut cnt = 0;
        for step in 0..LEADING_EDGE_BURST_BUDGET {
            let now = 100 + u64::from(step);
            assert_eq!(leading_edge_refresh_delay_ms(now, last, cnt), 0);
            (last, cnt) = next_damage_burst_state(now, last, cnt);
            assert_eq!(cnt, step + 1);
        }
        // Once the leading-edge budget is exhausted, coalesce at 100 Hz (10 ms).
        assert_eq!(
            leading_edge_refresh_delay_ms(last, last, cnt),
            REFRESH_DELAY_MS
        );
        assert_eq!(leading_edge_refresh_delay_ms(last + 3, last, cnt), 7);
        assert_eq!(leading_edge_refresh_delay_ms(last + 9, last, cnt), 1);
        assert_eq!(leading_edge_refresh_delay_ms(last + 10, last, cnt), 0);
        // After an idle gap >= REFRESH_DELAY_MS, budget resets to 1 on the next flush.
        let (last_idle, cnt_idle) = next_damage_burst_state(250, last, cnt);
        assert_eq!((last_idle, cnt_idle), (250, 1));
        assert_eq!(leading_edge_refresh_delay_ms(252, last_idle, cnt_idle), 0);
    }

    #[test]
    fn timer_action_promotes_non_damage_wait_only_on_zero_delay_damage() {
        assert_eq!(
            decide_refresh_timer_action(false, false, false, 100, 0, 0),
            (Some(TimerAction::Start(REFRESH_DELAY_MS)), true, true)
        );
        assert_eq!(
            decide_refresh_timer_action(true, true, true, 100, 0, 0),
            (Some(TimerAction::PromoteImmediate), true, false)
        );
        assert_eq!(
            decide_refresh_timer_action(true, true, true, 105, 100, LEADING_EDGE_BURST_BUDGET),
            (None, true, true)
        );
        assert_eq!(
            decide_refresh_timer_action(true, false, true, 100, 0, 0),
            (None, true, false)
        );
    }
}
