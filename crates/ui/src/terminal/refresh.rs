//! Schedule terminal damage and synchronize window dimensions, cursors and scrollback.
use super::cells::{
    reovim_terminal_refresh_screen, reovim_terminal_refresh_scrollback,
    reovim_terminal_row_to_linenr,
};
use super::*;
use crate::{
    autocmd::context::is_aucmd_win,
    cursor::{
        shape::Entry,
        viewport::{scroll::curs_columns, set_topline, win_col_off},
    },
    event::{
        multiqueue as q,
        watchers::{time_watcher_close, time_watcher_init, time_watcher_start, time_watcher_stop},
    },
    screen::redraw_buf_line_later,
    ui::{ui_busy_start, ui_busy_stop, ui_mode_info_set},
    value::mbyte::direct::mb_check_adjust_col,
};
#[repr(C)]
pub(super) struct Refresh {
    pub(super) row: usize,
    pub(super) col: usize,
    pub(super) visible: usize,
    pub(super) blink: usize,
    pub(super) shape: usize,
    pub(super) want_cursor: usize,
    pub(super) resize: usize,
    pub(super) resize_cb: usize,
    pub(super) sync: usize,
    pub(super) events: usize,
    pub(super) buf_lines: usize,
    pub(super) buf_last: usize,
    pub(super) buf_win_count: usize,
    pub(super) buf_win_items: usize,
    pub(super) info_line: usize,
    pub(super) tp_first: usize,
    pub(super) tp_next: usize,
    pub(super) win_next: usize,
    pub(super) win_buf: usize,
    pub(super) view_height: usize,
    pub(super) view_width: usize,
    pub(super) leftcol: usize,
    pub(super) topline: usize,
    pub(super) cursor: usize,
    pub(super) win_rl: usize,
    pub(super) timer: Terminal,
    pub(super) timer_events: *mut *mut Queue,
    pub(super) main_loop: Terminal,
    pub(super) shape_entry: *mut Entry,
    pub(super) block: i32,
    pub(super) hor: i32,
    pub(super) ver: i32,
}
use reovim_base::{
    Position,
    typed_refs::{
        LiveBuffer, LiveBufferMut, LiveFMarkMut, LiveWinInfoMut, LiveWindow, LiveWindowMut, buf,
        fmark, win, wininfo,
    },
};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::Instant;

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

fn windows(mut action: impl FnMut(LiveWindow<'_>)) {
    use crate::value::window::host as win_host;
    let curtab = win_host::curtab_live();
    let mut tab = win_host::firsttab_live();
    while let Some(tp) = tab {
        let mut win = if Some(tp) == curtab {
            win_host::firstwin_live()
        } else {
            tp.first_win()
        };
        while let Some(wp) = win {
            action(wp);
            win = wp.next();
        }
        tab = tp.next();
    }
}

fn windows_mut(mut action: impl FnMut(&mut LiveWindowMut<'_>)) {
    use crate::value::window::host as win_host;
    let curtab = win_host::curtab_live();
    let mut tab = win_host::firsttab_live_mut();
    while let Some(mut tp) = tab {
        let mut win = if curtab.is_some_and(|ct| ct.raw() == tp.as_ref().raw()) {
            win_host::firstwin_live_mut()
        } else {
            tp.first_win_mut()
        };
        while let Some(mut wp) = win {
            action(&mut wp);
            win = wp.into_next();
        }
        tab = tp.into_next();
    }
}

fn bump_fmark_line(mut mark: LiveFMarkMut<'_>, n: i32, added: i32) {
    let mut pos = mark.as_ref().read(fmark::POSITION);
    if n == pos.line + added {
        pos.line = n;
        mark.write(fmark::POSITION, pos);
    }
}

pub(crate) unsafe extern "C" fn reovim_terminal_init() {
    let h = retired::refresh_host();
    // SAFETY: `h.main_loop`, `h.timer`, `h.timer_events`, and `transport().events` are
    // main-thread process-lifetime loop/watcher slots initialized once on startup.
    unsafe {
        time_watcher_init(h.main_loop, h.timer, ptr::null_mut());
        *h.timer_events = q::reovim_multiqueue_new_child(*retired::transport().events);
    }
}
pub(crate) unsafe extern "C" fn reovim_terminal_teardown() {
    let h = retired::refresh_host();
    // SAFETY: `h.timer` and `h.timer_events` were initialized by `reovim_terminal_init` on
    // the main loop and are torn down once on exit.
    unsafe {
        time_watcher_stop(h.timer);
        q::reovim_multiqueue_free(*h.timer_events);
        time_watcher_close(h.timer, None);
    }
    retired::clear_dirty_terminals();
}
pub(super) unsafe extern "C" fn reovim_terminal_invalidate_terminal(
    term: Terminal,
    start: i32,
    end: i32,
) {
    let h = retired::refresh_host();
    let t = retired::transport();
    let is_damage = start >= 0 && end > start;
    // SAFETY: Caller passes a live `Terminal` (`TermData`) on the main thread, and `h.timer`
    // is initialized on the main loop.
    unsafe {
        if start != -1 && end != -1 {
            write(term, t.start, read::<i32>(term, t.start).min(start));
            write(term, t.end, read::<i32>(term, t.end).max(end));
        }
        if read::<bool>(term, h.sync) {
            return;
        }
        super::cells::mark_dirty(term);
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
            Some(TimerAction::Start(delay)) => {
                time_watcher_start(h.timer, reovim_terminal_refresh_timer_cb, delay, 0);
            }
            Some(TimerAction::PromoteImmediate) => {
                time_watcher_stop(h.timer);
                time_watcher_start(h.timer, reovim_terminal_refresh_timer_cb, 0, 0);
            }
            None => {}
        }
    }
}
pub(super) unsafe fn reovim_term_movecursor(term: Terminal, row: i32, col: i32) {
    let h = retired::refresh_host();
    // SAFETY: Caller passes a live `Terminal` (`TermData`) on the main thread.
    unsafe {
        write(term, h.row, row);
        write(term, h.col, col);
        reovim_terminal_invalidate_terminal(term, -1, -1);
    }
}
pub unsafe extern "C" fn reovim_terminal_check_refresh() {
    let h = retired::refresh_host();
    // SAFETY: `h.timer_events` was initialized on the main loop by `reovim_terminal_init`.
    unsafe {
        q::reovim_multiqueue_process_events(*h.timer_events);
    }
}
unsafe extern "C" fn reovim_terminal_refresh_timer_cb(_timer: Terminal, _data: Terminal) {
    let h = retired::refresh_host();
    let t = retired::transport();
    REFRESH_PENDING.store(false, Ordering::Relaxed);
    WAITING_ON_NON_DAMAGE.store(false, Ordering::Relaxed);
    let mut flushed_damage = false;
    // SAFETY: `EXITING` is a valid process-lifetime global, `dirty` holds live `Terminal`
    // handles queued on the main thread, and `block_autocmds`/`unblock_autocmds` are paired.
    unsafe {
        if *EXITING {
            return;
        }
        block_autocmds();
        // Buffer callbacks may deliver new damage while this batch is refreshing.
        let dirty = retired::take_dirty_terminals();
        for term in dirty {
            if !read::<bool>(term, h.sync) {
                if read::<i32>(term, t.start) < read::<i32>(term, t.end) {
                    flushed_damage = true;
                }
                reovim_terminal_refresh_terminal(term);
            }
        }
        unblock_autocmds();
    }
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
unsafe extern "C" fn reovim_terminal_state_change_event(argv: *mut Terminal) {
    // SAFETY: Event queue supplies `argv[0]` holding the buffer handle as `isize`, and
    // `find_buffer` returns null or a live `buf_T` on the main thread.
    unsafe {
        let buf = crate::api::helpers::find_buffer(*argv as isize as i32);
        if let Some(live_buf) = LiveBuffer::from_raw(buf)
            && !live_buf.read(buf::TERMINAL).is_null()
        {
            redraw_buf_line_later(live_buf.as_ptr(), live_buf.line_count(), false);
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_terminal_set_state(term: Terminal, suspended: bool) {
    let h = retired::refresh_host();
    let t = retired::transport();
    // SAFETY: Caller passes a live `Terminal` (`TermData`) on the main thread, and
    // `h.timer_events` is an initialized main-loop multiqueue.
    unsafe {
        if reovim_terminal_suspended(term) != suspended {
            let mut argv = [ptr::null_mut(); 10];
            argv[0] = reovim_terminal_buf(term) as isize as Terminal;
            q::reovim_multiqueue_put_event(
                *h.timer_events,
                Event {
                    handler: Some(reovim_terminal_state_change_event),
                    argv,
                },
            );
        }
        write(term, t.suspended, suspended);
    }
}
pub unsafe extern "C" fn reovim_terminal_check_size(term: Terminal) {
    let h = retired::refresh_host();
    // SAFETY: Caller passes a live `Terminal` (`TermData`) on the main thread, and all live
    // windows visited by `windows` are valid for `win_col_off`.
    unsafe {
        if !reovim_terminal_running(term) {
            return;
        }
        let Some((curh, curw)) = emulator::size(term) else {
            return;
        };
        let (mut w, mut height) = (0u16, 0u16);
        windows(|win| {
            if !is_aucmd_win(win.as_ptr())
                && let Some(buf) = win.buffer()
                && buf.read(buf::TERMINAL) == term
            {
                let avail_w = (win.view_width() - win_col_off(win.as_ptr())).max(0) as u16;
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
        write(term, h.resize, true);
        reovim_terminal_invalidate_terminal(term, -1, -1);
    }
}
unsafe extern "C" fn reovim_terminal_refresh_size(term: Terminal, _buf: Terminal) -> bool {
    let h = retired::refresh_host();
    let t = retired::transport();
    // SAFETY: Caller passes a live `Terminal` (`TermData`) on the main thread; `h.resize_cb`
    // holds a valid C callback expecting `(width, height, t.data)`.
    unsafe {
        if !read::<bool>(term, h.resize) || !reovim_terminal_running(term) {
            return false;
        }
        write(term, h.resize, false);
        let (height, width) = emulator::size(term).unwrap_or_default();
        write(term, t.start, 0i32);
        write(term, t.end, height);
        read::<unsafe extern "C" fn(u16, u16, Terminal)>(term, h.resize_cb)(
            width as u16,
            height as u16,
            read(term, t.data),
        );
        true
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_check_cursor() {
    let h = retired::refresh_host();
    let term = current();
    let Some(curbuf) = crate::value::window::host::curbuf_live() else {
        return;
    };
    let Some(mut curwin) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let n = curbuf.line_count();
    // SAFETY: `term` is the current buffer's live `TermData`, `curwin` is a live window, and
    // `STATE` is an initialized main-thread global.
    unsafe {
        let mut pos = curwin.as_ref().read(win::CURSOR);
        pos.line = n.min(reovim_terminal_row_to_linenr(term, read(term, h.row)));
        curwin.write(win::CURSOR, pos);
        let top = (n - curwin.as_ref().view_height() + 1).max(1);
        if top != curwin.as_ref().topline() {
            set_topline(curwin.as_ptr(), top);
        }
        let in_terminal_mode = *STATE & 0x80 != 0;
        if reovim_terminal_suspended(term) && in_terminal_mode {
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
            crate::cursor::reovim_coladvance(curwin.raw(), (read::<i32>(term, h.col) + off).max(0));
        }
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_adjust_topline_cursor(
    term: Terminal,
    buf: Terminal,
    added: i32,
) {
    // SAFETY: Caller passes a live `Terminal` (`TermData`) and a live `buf_T` pointer;
    // `buf`'s `INFOS_ITEMS` array holds `INFOS_SIZE` valid `wininfo_T` pointers.
    unsafe {
        let Some(live_buf) = LiveBufferMut::from_raw(buf) else {
            return;
        };
        let n = live_buf.as_ref().line_count();
        windows_mut(|win| {
            if win
                .as_ref()
                .buffer()
                .is_some_and(|b| b.raw() == live_buf.raw())
            {
                if crate::value::window::host::curwin_live().is_some_and(|cw| cw.raw() == win.raw())
                    && reovim_terminal_is_focused(term)
                {
                    reovim_terminal_check_cursor();
                } else {
                    let mut pos = win.as_ref().read(win::CURSOR);
                    if n == pos.line + added {
                        pos.line = n;
                        win.write(win::CURSOR, pos);
                        let top = (n - win.as_ref().view_height() + 1).max(1);
                        set_topline(win.as_ptr(), top);
                    } else {
                        pos.line = pos.line.min(n);
                        win.write(win::CURSOR, pos);
                    }
                    mb_check_adjust_col(win.as_ptr());
                }
            }
        });
        if let Some(last_mark) = LiveFMarkMut::from_raw(live_buf.field_ptr(buf::LAST_CURSOR)) {
            bump_fmark_line(last_mark, n, added);
        }
        let count = live_buf.as_ref().read(buf::INFOS_SIZE);
        let items_ptr = live_buf
            .as_ref()
            .read(buf::INFOS_ITEMS)
            .cast::<*mut c_void>();
        let items = if items_ptr.is_null() || count == 0 {
            &[]
        } else {
            slice::from_raw_parts(items_ptr, count)
        };
        for &raw_info in items {
            if let Some(info) = LiveWinInfoMut::from_raw(raw_info)
                && let Some(mark) = LiveFMarkMut::from_raw(info.field_ptr(wininfo::MARK))
            {
                bump_fmark_line(mark, n, added);
            }
        }
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_refresh_terminal(term: Terminal) {
    let h = retired::refresh_host();
    let t = retired::transport();
    // SAFETY: Caller passes a live `Terminal` (`TermData`); `find_buffer` returns null or a
    // live `buf_T`, and `t.events` / `term`'s event queue are valid multiqueues.
    unsafe {
        let Some(live_buf) =
            LiveBuffer::from_raw(crate::api::helpers::find_buffer(reovim_terminal_buf(term)))
        else {
            return;
        };
        if emulator::busy(term) {
            // Reached from editor code run by an emulator callback: retry later.
            reovim_terminal_invalidate_terminal(term, -1, -1);
            return;
        }
        let buf = live_buf.as_ptr();
        let n = live_buf.line_count();
        let resized = reovim_terminal_refresh_size(term, buf);
        reovim_terminal_refresh_scrollback(term, buf);
        reovim_terminal_refresh_screen(term, buf);
        reovim_terminal_adjust_topline_cursor(term, buf, live_buf.line_count() - n);
        if resized {
            windows_mut(|win| {
                if win
                    .as_ref()
                    .buffer()
                    .is_some_and(|b| b.raw() == live_buf.raw())
                    && win.as_ref().leftcol() != 0
                {
                    win.write(win::LEFTCOL, 0i32);
                    curs_columns(win.as_ptr(), 1);
                }
            });
        }
        q::reovim_multiqueue_move_events(*t.events, read(term, h.events));
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_refresh_cursor(term: Terminal, visible: *mut bool) {
    let h = retired::refresh_host();
    // SAFETY: Caller passes a live `Terminal` (`TermData`), a valid `visible` pointer, and
    // `h.shape_entry` points to the static terminal entry in `shape_table`.
    unsafe {
        if !reovim_terminal_is_focused(term) {
            return;
        }
        let desired = read::<bool>(term, h.visible);
        if let Some(vis) = visible.as_mut()
            && *vis != desired
        {
            *vis = desired;
            if desired {
                ui_busy_stop();
            } else {
                ui_busy_start();
            }
        }
        if !read::<bool>(term, h.want_cursor) {
            return;
        }
        write(term, h.want_cursor, false);
        let shape = &mut *h.shape_entry;
        let blink = if read::<bool>(term, h.blink) { 500 } else { 0 };
        shape.blinkon = blink;
        shape.blinkoff = blink;
        match read::<i32>(term, h.shape) {
            1 => shape.shape = h.block,
            2 => {
                shape.shape = h.hor;
                shape.percentage = 20;
            }
            3 => {
                shape.shape = h.ver;
                shape.percentage = 25;
            }
            _ => {}
        }
    }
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
