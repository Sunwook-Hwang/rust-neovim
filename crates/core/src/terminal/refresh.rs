//! Schedule terminal damage and synchronize window dimensions, cursors and scrollback.
use super::cells::{
    reovim_terminal_refresh_screen, reovim_terminal_refresh_scrollback,
    reovim_terminal_row_to_linenr,
};
use super::*;
use crate::{
    cursor::shape::Entry,
    event::multiqueue as q,
    garray::ArrayHost,
    maps::{Set, reovim_set_destroy},
};
#[repr(C)]
#[derive(Clone, Copy)]
struct Rect {
    start: i32,
    end: i32,
    left: i32,
    right: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Pos {
    row: i32,
    col: i32,
}
#[repr(C)]
struct Refresh {
    row: usize,
    col: usize,
    visible: usize,
    blink: usize,
    shape: usize,
    want_cursor: usize,
    resize: usize,
    resize_cb: usize,
    sync: usize,
    events: usize,
    buf_lines: usize,
    buf_last: usize,
    buf_win_count: usize,
    buf_win_items: usize,
    info_line: usize,
    tp_first: usize,
    tp_next: usize,
    win_next: usize,
    win_buf: usize,
    view_height: usize,
    view_width: usize,
    leftcol: usize,
    topline: usize,
    cursor: usize,
    win_rl: usize,
    timer: Terminal,
    timer_events: *mut *mut Queue,
    main_loop: Terminal,
    waiting: *mut bool,
    dirty: *mut Set,
    shape_entry: *mut Entry,
    block: i32,
    hor: i32,
    ver: i32,
}
unsafe extern "C" {
    static reovim_terminal_refresh: Refresh;
    static reovim_array_host: ArrayHost;
    static mut first_tabpage: Terminal;
    static mut curtab: Terminal;
    static mut firstwin: Terminal;
    static mut curwin: Terminal;
    fn time_watcher_init(loop_: Terminal, timer: Terminal, data: Terminal);
    fn time_watcher_start(
        timer: Terminal,
        cb: unsafe extern "C" fn(Terminal, Terminal),
        ms: u64,
        repeat: u64,
    );
    fn time_watcher_stop(timer: Terminal);
    fn time_watcher_close(timer: Terminal, cb: Option<unsafe extern "C" fn(Terminal, Terminal)>);
    fn is_aucmd_win(win: Terminal) -> bool;
    fn win_col_off(win: Terminal) -> i32;
    fn vterm_set_size(vt: Terminal, height: i32, width: i32);
    fn set_topline(win: Terminal, lnum: i32);
    fn coladvance(win: Terminal, col: i32) -> i32;
    fn curs_columns(win: Terminal, scroll: i32);
    fn mb_check_adjust_col(win: Terminal);
    fn ui_mode_info_set();
    fn ui_busy_start();
    fn ui_busy_stop();
    fn redraw_buf_line_later(buf: Terminal, line: i32, invert: bool);
}
unsafe fn windows(mut action: impl FnMut(Terminal)) {
    unsafe {
        let h = &reovim_terminal_refresh;
        let mut tab = first_tabpage;
        while !tab.is_null() {
            let mut win = if tab == curtab {
                firstwin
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
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_init() {
    unsafe {
        let h = &reovim_terminal_refresh;
        time_watcher_init(h.main_loop, h.timer, ptr::null_mut());
        *h.timer_events = q::reovim_multiqueue_new_child(
            *reovim_terminal_transport.events,
            &raw const reovim_allocation_host,
        );
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_teardown() {
    unsafe {
        let h = &reovim_terminal_refresh;
        time_watcher_stop(h.timer);
        q::reovim_multiqueue_free(*h.timer_events, &raw const reovim_allocation_host);
        time_watcher_close(h.timer, None);
        reovim_set_destroy(h.dirty, &raw const reovim_array_host);
        h.dirty.write(core::mem::zeroed());
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_invalidate_terminal(
    term: Terminal,
    start: i32,
    end: i32,
) {
    unsafe {
        let h = &reovim_terminal_refresh;
        let t = &reovim_terminal_transport;
        if start != -1 && end != -1 {
            write(term, t.start, read::<i32>(term, t.start).min(start));
            write(term, t.end, read::<i32>(term, t.end).max(end));
        }
        if read::<bool>(term, h.sync) {
            return;
        }
        super::cells::mark_dirty(term);
        if !*h.waiting {
            time_watcher_start(h.timer, reovim_terminal_refresh_timer_cb, 10, 0);
            *h.waiting = true;
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_damage(area: Rect, term: Terminal) -> i32 {
    unsafe {
        reovim_terminal_invalidate_terminal(term, area.start, area.end);
    }
    1
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_moverect(dest: Rect, src: Rect, term: Terminal) -> i32 {
    unsafe {
        reovim_terminal_invalidate_terminal(term, dest.start.min(src.start), dest.end.max(src.end));
    }
    1
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_movecursor(
    pos: Pos,
    _old: Pos,
    _visible: i32,
    term: Terminal,
) -> i32 {
    unsafe {
        let h = &reovim_terminal_refresh;
        write(term, h.row, pos.row);
        write(term, h.col, pos.col);
        reovim_terminal_invalidate_terminal(term, -1, -1);
    }
    1
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_check_refresh() {
    unsafe {
        q::reovim_multiqueue_process_events(
            *reovim_terminal_refresh.timer_events,
            &raw const reovim_allocation_host,
        );
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_refresh_timer_cb(_timer: Terminal, _data: Terminal) {
    unsafe {
        let h = &reovim_terminal_refresh;
        *h.waiting = false;
        if exiting {
            return;
        }
        block_autocmds();
        // Buffer callbacks may deliver new damage while this batch is refreshing.
        let mut dirty = ptr::replace(h.dirty, core::mem::zeroed());
        for i in 0..dirty.hash.keys as usize {
            let term = *dirty.keys.cast::<Terminal>().add(i);
            if !read::<bool>(term, h.sync) {
                reovim_terminal_refresh_terminal(term);
            }
        }
        reovim_set_destroy(&raw mut dirty, &raw const reovim_array_host);
        unblock_autocmds();
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_state_change_event(argv: *mut Terminal) {
    unsafe {
        let h = &reovim_terminal_refresh;
        let buf = reovim_api_helpers_host.find_buffer(*argv as isize as i32);
        if !buf.is_null() && !read::<Terminal>(buf, reovim_terminal_transport.buf_term).is_null() {
            redraw_buf_line_later(buf, read(buf, h.buf_lines), false);
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_set_state(term: Terminal, suspended: bool) {
    unsafe {
        if reovim_terminal_suspended(term) != suspended {
            let mut argv = [ptr::null_mut(); 10];
            argv[0] = reovim_terminal_buf(term) as isize as Terminal;
            q::reovim_multiqueue_put_event(
                *reovim_terminal_refresh.timer_events,
                Event {
                    handler: Some(reovim_terminal_state_change_event),
                    argv,
                },
                &raw const reovim_allocation_host,
            );
        }
        write(term, reovim_terminal_transport.suspended, suspended);
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_check_size(term: Terminal) {
    unsafe {
        if !reovim_terminal_running(term) {
            return;
        }
        let h = &reovim_terminal_refresh;
        let t = &reovim_terminal_transport;
        let mut curh = 0;
        let mut curw = 0;
        vterm_get_size(vt(term), &raw mut curh, &raw mut curw);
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
        vterm_set_size(vt(term), i32::from(height), i32::from(w));
        vterm_screen_flush_damage(read(term, t.vts));
        write(term, h.resize, true);
        reovim_terminal_invalidate_terminal(term, -1, -1);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_refresh_size(term: Terminal, _buf: Terminal) -> bool {
    unsafe {
        let h = &reovim_terminal_refresh;
        let t = &reovim_terminal_transport;
        if !read::<bool>(term, h.resize) || !reovim_terminal_running(term) {
            return false;
        }
        write(term, h.resize, false);
        let mut height = 0;
        let mut width = 0;
        vterm_get_size(vt(term), &raw mut height, &raw mut width);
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
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_check_cursor() {
    unsafe {
        let h = &reovim_terminal_refresh;
        let term = current();
        let n: i32 = read(curbuf, h.buf_lines);
        write(
            curwin,
            h.cursor,
            n.min(reovim_terminal_row_to_linenr(term, read(term, h.row))),
        );
        let top = (n - read::<i32>(curwin, h.view_height) + 1).max(1);
        if top != read::<i32>(curwin, h.topline) {
            set_topline(curwin, top);
        }
        if reovim_terminal_suspended(term) && State & 0x80 != 0 {
            write(curwin, h.cursor, [n, 0, 0]);
        } else {
            let off = if State & 0x80 != 0 {
                0
            } else if read::<i32>(curwin, h.win_rl) != 0 {
                1
            } else {
                -1
            };
            coladvance(curwin, (read::<i32>(term, h.col) + off).max(0));
        }
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_adjust_topline_cursor(
    term: Terminal,
    buf: Terminal,
    added: i32,
) {
    unsafe {
        let h = &reovim_terminal_refresh;
        let n: i32 = read(buf, h.buf_lines);
        windows(|win| {
            if read::<Terminal>(win, h.win_buf) == buf {
                if win == curwin && reovim_terminal_is_focused(term) {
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
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_refresh_terminal(term: Terminal) {
    unsafe {
        let h = &reovim_terminal_refresh;
        let t = &reovim_terminal_transport;
        let buf = reovim_api_helpers_host.find_buffer(reovim_terminal_buf(term));
        if buf.is_null() {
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
        q::reovim_multiqueue_move_events(
            *t.events,
            read(term, h.events),
            &raw const reovim_allocation_host,
        );
    }
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_refresh_cursor(term: Terminal, visible: *mut bool) {
    unsafe {
        if !reovim_terminal_is_focused(term) {
            return;
        }
        let h = &reovim_terminal_refresh;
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
