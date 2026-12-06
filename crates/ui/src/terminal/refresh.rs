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
    maps::{Set, reovim_set_destroy},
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
    pub(super) waiting: *mut bool,
    pub(super) dirty: *mut Set,
    pub(super) shape_entry: *mut Entry,
    pub(super) block: i32,
    pub(super) hor: i32,
    pub(super) ver: i32,
}
use crate::cursor::retired::entry_coladvance as coladvance;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::time::Instant;

const REFRESH_DELAY_MS: u64 = 10;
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

unsafe fn windows(mut action: impl FnMut(Terminal)) {
    unsafe {
        let h = retired::refresh_host();
        let mut tab = *crate::startup::globals_retired::first_tabpage
            .get()
            .cast::<Terminal>();
        while !tab.is_null() {
            let mut win = if tab
                == *crate::startup::globals_retired::curtab
                    .get()
                    .cast::<Terminal>()
            {
                *crate::startup::globals_retired::firstwin
                    .get()
                    .cast::<Terminal>()
            } else {
                read(tab, h.tp_first)
            };
            while !win.is_null() {
                action(win);
                win = read(win, h.win_next);
            }
            tab = read(tab, h.tp_next);
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_terminal_init() {
    unsafe {
        let h = retired::refresh_host();
        time_watcher_init(h.main_loop, h.timer, ptr::null_mut());
        *h.timer_events = q::reovim_multiqueue_new_child(*retired::transport().events);
    }
}
pub(crate) unsafe extern "C" fn reovim_terminal_teardown() {
    unsafe {
        let h = retired::refresh_host();
        time_watcher_stop(h.timer);
        q::reovim_multiqueue_free(*h.timer_events);
        time_watcher_close(h.timer, None);
        reovim_set_destroy(h.dirty);
        h.dirty.write(core::mem::zeroed());
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_invalidate_terminal(
    term: Terminal,
    start: i32,
    end: i32,
) {
    unsafe {
        let h = retired::refresh_host();
        let t = retired::transport();
        if start != -1 && end != -1 {
            write(term, t.start, read::<i32>(term, t.start).min(start));
            write(term, t.end, read::<i32>(term, t.end).max(end));
        }
        if read::<bool>(term, h.sync) {
            return;
        }
        super::cells::mark_dirty(term);
        let is_damage = start >= 0 && end > start;
        if !*h.waiting {
            let delay = if is_damage {
                leading_edge_refresh_delay_ms(
                    monotonic_ms(),
                    LAST_DAMAGE_REFRESH_MS.load(Ordering::Relaxed),
                    LEADING_EDGE_BURST_COUNT.load(Ordering::Relaxed),
                )
            } else {
                REFRESH_DELAY_MS
            };
            WAITING_ON_NON_DAMAGE.store(!is_damage && delay > 0, Ordering::Relaxed);
            time_watcher_start(h.timer, reovim_terminal_refresh_timer_cb, delay, 0);
            *h.waiting = true;
        } else if is_damage
            && WAITING_ON_NON_DAMAGE.load(Ordering::Relaxed)
            && leading_edge_refresh_delay_ms(
                monotonic_ms(),
                LAST_DAMAGE_REFRESH_MS.load(Ordering::Relaxed),
                LEADING_EDGE_BURST_COUNT.load(Ordering::Relaxed),
            ) == 0
        {
            WAITING_ON_NON_DAMAGE.store(false, Ordering::Relaxed);
            time_watcher_stop(h.timer);
            time_watcher_start(h.timer, reovim_terminal_refresh_timer_cb, 0, 0);
        }
    }
}
pub(super) unsafe fn reovim_term_movecursor(term: Terminal, row: i32, col: i32) {
    unsafe {
        let h = retired::refresh_host();
        write(term, h.row, row);
        write(term, h.col, col);
        reovim_terminal_invalidate_terminal(term, -1, -1);
    }
}
pub unsafe extern "C" fn reovim_terminal_check_refresh() {
    unsafe {
        q::reovim_multiqueue_process_events(*retired::refresh_host().timer_events);
    }
}
unsafe extern "C" fn reovim_terminal_refresh_timer_cb(_timer: Terminal, _data: Terminal) {
    unsafe {
        let h = retired::refresh_host();
        *h.waiting = false;
        WAITING_ON_NON_DAMAGE.store(false, Ordering::Relaxed);
        if *EXITING {
            return;
        }
        block_autocmds();
        // Buffer callbacks may deliver new damage while this batch is refreshing.
        let mut dirty = ptr::replace(h.dirty, core::mem::zeroed());
        let t = retired::transport();
        let mut flushed_damage = false;
        for i in 0..dirty.hash.keys as usize {
            let term = *dirty.keys.cast::<Terminal>().add(i);
            if !read::<bool>(term, h.sync) {
                if read::<i32>(term, t.start) < read::<i32>(term, t.end) {
                    flushed_damage = true;
                }
                reovim_terminal_refresh_terminal(term);
            }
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
        reovim_set_destroy(&raw mut dirty);
        unblock_autocmds();
    }
}
unsafe extern "C" fn reovim_terminal_state_change_event(argv: *mut Terminal) {
    unsafe {
        let h = retired::refresh_host();
        let buf = crate::api::helpers::find_buffer(*argv as isize as i32);
        if !buf.is_null() && !read::<Terminal>(buf, retired::transport().buf_term).is_null() {
            redraw_buf_line_later(buf, read(buf, h.buf_lines), false);
        }
    }
}
pub(crate) unsafe extern "C" fn reovim_terminal_set_state(term: Terminal, suspended: bool) {
    unsafe {
        if reovim_terminal_suspended(term) != suspended {
            let mut argv = [ptr::null_mut(); 10];
            argv[0] = reovim_terminal_buf(term) as isize as Terminal;
            q::reovim_multiqueue_put_event(
                *retired::refresh_host().timer_events,
                Event {
                    handler: Some(reovim_terminal_state_change_event),
                    argv,
                },
            );
        }
        write(term, retired::transport().suspended, suspended);
    }
}
pub unsafe extern "C" fn reovim_terminal_check_size(term: Terminal) {
    unsafe {
        if !reovim_terminal_running(term) {
            return;
        }
        let h = retired::refresh_host();
        let t = retired::transport();
        let Some((curh, curw)) = emulator::size(term) else {
            return;
        };
        let (mut w, mut height) = (0u16, 0u16);
        windows(|win| {
            if !is_aucmd_win(win) {
                let buf: Terminal = read(win, h.win_buf);
                if !buf.is_null() && read::<Terminal>(buf, t.buf_term) == term {
                    w = w.max((read::<i32>(win, h.view_width) - win_col_off(win)).max(0) as u16);
                    height = i32::from(height).max(read(win, h.view_height)) as u16;
                }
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
    unsafe {
        let h = retired::refresh_host();
        let t = retired::transport();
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
    unsafe {
        let h = retired::refresh_host();
        let term = current();
        let n: i32 = read(*CURBUF, h.buf_lines);
        write(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<Terminal>(),
            h.cursor,
            n.min(reovim_terminal_row_to_linenr(term, read(term, h.row))),
        );
        let top = (n - read::<i32>(
            *crate::startup::globals_retired::curwin
                .get()
                .cast::<Terminal>(),
            h.view_height,
        ) + 1)
            .max(1);
        if top
            != read::<i32>(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>(),
                h.topline,
            )
        {
            set_topline(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>(),
                top,
            );
        }
        if reovim_terminal_suspended(term) && *STATE & 0x80 != 0 {
            write(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>(),
                h.cursor,
                [n, 0, 0],
            );
        } else {
            let off = if *STATE & 0x80 != 0 {
                0
            } else if read::<i32>(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>(),
                h.win_rl,
            ) != 0
            {
                1
            } else {
                -1
            };
            coladvance(
                *crate::startup::globals_retired::curwin
                    .get()
                    .cast::<Terminal>(),
                (read::<i32>(term, h.col) + off).max(0),
            );
        }
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_adjust_topline_cursor(
    term: Terminal,
    buf: Terminal,
    added: i32,
) {
    unsafe {
        let h = retired::refresh_host();
        let n: i32 = read(buf, h.buf_lines);
        windows(|win| {
            if read::<Terminal>(win, h.win_buf) == buf {
                if win
                    == *crate::startup::globals_retired::curwin
                        .get()
                        .cast::<Terminal>()
                    && reovim_terminal_is_focused(term)
                {
                    reovim_terminal_check_cursor();
                } else {
                    let line: i32 = read(win, h.cursor);
                    if n == line + added {
                        write(win, h.cursor, n);
                        set_topline(win, (n - read::<i32>(win, h.view_height) + 1).max(1));
                    } else {
                        write(win, h.cursor, line.min(n));
                    }
                    mb_check_adjust_col(win);
                }
            }
        });
        if n == read::<i32>(buf, h.buf_last) + added {
            write(buf, h.buf_last, n);
        }
        let items = read::<*mut Terminal>(buf, h.buf_win_items);
        for i in 0..read::<usize>(buf, h.buf_win_count) {
            let info = *items.add(i);
            if n == read::<i32>(info, h.info_line) + added {
                write(info, h.info_line, n);
            }
        }
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_refresh_terminal(term: Terminal) {
    unsafe {
        let h = retired::refresh_host();
        let t = retired::transport();
        let buf = crate::api::helpers::find_buffer(reovim_terminal_buf(term));
        if buf.is_null() {
            return;
        }
        if emulator::busy(term) {
            // Reached from editor code run by an emulator callback: retry later.
            reovim_terminal_invalidate_terminal(term, -1, -1);
            return;
        }
        let n: i32 = read(buf, h.buf_lines);
        let resized = reovim_terminal_refresh_size(term, buf);
        reovim_terminal_refresh_scrollback(term, buf);
        reovim_terminal_refresh_screen(term, buf);
        reovim_terminal_adjust_topline_cursor(term, buf, read::<i32>(buf, h.buf_lines) - n);
        if resized {
            windows(|win| {
                if read::<Terminal>(win, h.win_buf) == buf && read::<i32>(win, h.leftcol) != 0 {
                    write(win, h.leftcol, 0i32);
                    curs_columns(win, 1);
                }
            });
        }
        q::reovim_multiqueue_move_events(*t.events, read(term, h.events));
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_refresh_cursor(term: Terminal, visible: *mut bool) {
    unsafe {
        if !reovim_terminal_is_focused(term) {
            return;
        }
        let h = retired::refresh_host();
        let desired = read::<bool>(term, h.visible);
        if *visible != desired {
            *visible = desired;
            if desired {
                ui_busy_stop()
            } else {
                ui_busy_start()
            }
        }
        if !read::<bool>(term, h.want_cursor) {
            return;
        }
        write(term, h.want_cursor, false);
        let shape = h.shape_entry;
        let blink = if read::<bool>(term, h.blink) { 500 } else { 0 };
        (*shape).blinkon = blink;
        (*shape).blinkoff = blink;
        match read::<i32>(term, h.shape) {
            1 => (*shape).shape = h.block,
            2 => {
                (*shape).shape = h.hor;
                (*shape).percentage = 20;
            }
            3 => {
                (*shape).shape = h.ver;
                (*shape).percentage = 25;
            }
            _ => {}
        }
        ui_mode_info_set();
    }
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
}
