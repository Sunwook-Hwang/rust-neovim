//! Allocate, attach and close terminal instances in the selected Neovim buffer.
use super::*;
use crate::{
    allocation::{reovim_xcalloc, reovim_xfree},
    decoration::{ApiData, ApiDict, ApiObject},
    event::multiqueue as q,
    maps,
    options::{OptionData, OptionString, OptionValue},
    value::{DictItem, Value},
};
use core::{ffi::CStr, mem};

#[repr(C)]
struct Owner {
    size: usize,
    opts: usize,
    opts_size: usize,
    handle: usize,
    buf_vars: usize,
    buf_flags: usize,
    buf_lines: usize,
    locked: usize,
    ffname: usize,
    old_height: usize,
    sb: usize,
    current_rows: usize,
    title: usize,
    selection_buf: usize,
    selection: usize,
    request: usize,
    pending: usize,
    refcount: usize,
    destroy: usize,
    close: usize,
    cursor_row: usize,
    colors: usize,
    win_buf: usize,
    win_next: usize,
    status: usize,
    cursor: usize,
    scb: usize,
    crb: usize,
    screen_cbs: Terminal,
    fallback: Terminal,
    select_cbs: Terminal,
    shape: *mut crate::cursor::shape::Entry,
    dirty: *mut maps::Set,
    kind: u32,
    opt_idx: i32,
    local: i32,
    string_kind: i32,
    empty: i32,
    damage: i32,
    block: i32,
    hor: i32,
    ver: i32,
    open: i32,
    close_event: i32,
    group: i32,
    set_prop: unsafe extern "C" fn(Terminal, i32, i32),
}
unsafe extern "C" {
    static reovim_terminal_owner: Owner;
    static reovim_array_host: crate::garray::ArrayHost;
    static mut curwin: Terminal;
    static mut firstwin: Terminal;
    fn vterm_new(rows: i32, cols: i32) -> Terminal;
    fn vterm_set_utf8(vt: Terminal, on: i32);
    fn vterm_obtain_screen(vt: Terminal) -> Terminal;
    fn vterm_screen_enable_altscreen(scr: Terminal, on: i32);
    fn vterm_screen_enable_reflow(scr: Terminal, on: bool);
    fn vterm_screen_set_callbacks(scr: Terminal, callbacks: Terminal, user: Terminal);
    fn vterm_screen_set_unrecognised_fallbacks(scr: Terminal, callbacks: Terminal, user: Terminal);
    fn vterm_screen_set_damage_merge(scr: Terminal, kind: i32);
    fn vterm_screen_reset(scr: Terminal, hard: i32);
    fn vterm_output_set_callback(
        vt: Terminal,
        cb: unsafe extern "C" fn(*const u8, usize, Terminal),
        user: Terminal,
    );
    fn vterm_state_set_selection_callbacks(
        state: Terminal,
        cb: Terminal,
        user: Terminal,
        buf: *mut u8,
        len: usize,
    );

    fn vterm_state_set_palette_color(state: Terminal, index: i32, col: *const [u8; 4]);
    fn vterm_free(vt: Terminal);
    fn set_option_value(idx: i32, v: OptionValue, scope: i32) -> *const u8;
    fn aucmd_prepbuf(save: Terminal, buf: Terminal);
    fn aucmd_restbuf(save: Terminal);
    fn apply_autocmds_group(
        event: i32,
        name: *const u8,
        io: *const u8,
        force: bool,
        group: i32,
        buf: Terminal,
        eap: Terminal,
        data: *mut ApiObject,
    ) -> bool;
    fn tv_dict_find(dict: Terminal, key: *const u8, len: isize) -> *mut DictItem;
    fn vim_to_object(value: *mut Value, arena: Terminal, reuse_strings: bool) -> ApiObject;
    fn get_globvar_dict() -> Terminal;
    fn api_free_object(value: ApiObject);
    fn name_to_color(p: *const u8, index: *mut i32) -> i32;
    fn is_autocmd_blocked() -> bool;
    fn get_v_event(save: Terminal) -> Terminal;
    fn restore_v_event(dict: Terminal, save: Terminal);
    fn tv_dict_add_nr(dict: Terminal, key: *const u8, len: usize, n: i64) -> i32;
    fn tv_dict_set_keys_readonly(dict: Terminal);
    fn ml_delete_buf(buf: Terminal, line: i32, message: bool) -> i32;
    fn deleted_lines_buf(buf: Terminal, line: i32, count: i32);
}
unsafe extern "C-unwind" {
    fn apply_autocmds(
        event: i32,
        name: *const core::ffi::c_char,
        io: *const core::ffi::c_char,
        force: bool,
        buf: Terminal,
    ) -> bool;
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_alloc(
    buf: Terminal,
    opts: Terminal,
    width: u16,
    height: u16,
) -> Terminal {
    unsafe {
        let h = &reovim_terminal_owner;
        let t = &reovim_terminal_transport;
        let term = reovim_xcalloc(1, h.size, &raw const reovim_allocation_host);
        ptr::copy_nonoverlapping(opts.cast::<u8>(), term.byte_add(h.opts).cast(), h.opts_size);
        write(term, t.buf_handle, read::<i32>(buf, h.handle));
        write(buf, t.buf_term, term);
        let vt = vterm_new(height.into(), width.into());
        write(term, t.vt, vt);
        vterm_set_utf8(vt, 1);
        let state = vterm_obtain_state(vt);
        let screen = vterm_obtain_screen(vt);
        write(term, t.vts, screen);
        vterm_screen_enable_altscreen(screen, 1);
        vterm_screen_enable_reflow(screen, true);
        vterm_screen_set_callbacks(screen, h.screen_cbs, term);
        vterm_screen_set_unrecognised_fallbacks(screen, h.fallback, term);
        vterm_screen_set_damage_merge(screen, h.damage);
        vterm_screen_reset(screen, 1);
        vterm_output_set_callback(vt, reovim_term_output_callback, term);
        let selection = reovim_xcalloc(1024, 1, &raw const reovim_allocation_host).cast::<u8>();
        write(term, h.selection_buf, selection);
        vterm_state_set_selection_callbacks(state, h.select_cbs, term, selection, 1024);
        let shape = if (*h.shape).shape == h.hor {
            2
        } else if (*h.shape).shape == h.ver {
            3
        } else {
            1
        };
        (h.set_prop)(state, 7, shape);
        let blink = i32::from((*h.shape).blinkon != 0 && (*h.shape).blinkoff != 0);
        (h.set_prop)(state, 2, blink);
        write(term, t.start, 0i32);
        write(term, t.end, i32::from(height));
        write(
            term,
            h.pending,
            q::reovim_multiqueue_new(None, ptr::null_mut(), &raw const reovim_allocation_host),
        );
        if read::<i32>(buf, h.buf_flags) & h.empty == 0 {
            let lines = read::<i32>(buf, h.buf_lines);
            while read::<i32>(buf, h.buf_flags) & h.empty == 0 {
                ml_delete_buf(buf, 1, false);
            }
            deleted_lines_buf(buf, 1, lines);
        }
        write(term, h.old_height, 1i32);
        term
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_get_config_string(buf: Terminal, key: *const u8) -> *mut u8 {
    unsafe {
        let h = &reovim_terminal_owner;
        let len = CStr::from_ptr(key.cast()).to_bytes().len() as isize;
        for dict in [read(buf, h.buf_vars), get_globvar_dict()] {
            let item = tv_dict_find(dict, key, len);
            if item.is_null() {
                continue;
            }
            // Copy strings so nested values and the selected name have independent ownership.
            let value = vim_to_object(&raw mut (*item).value, ptr::null_mut(), false);
            if value.kind == 4 {
                return value.data.string.data;
            }
            api_free_object(value);
            if value.kind != 0 {
                break;
            }
        }
        ptr::null_mut()
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_open(slot: *mut Terminal, buf: Terminal, aco: Terminal) {
    unsafe {
        let term = *slot;
        let h = &reovim_terminal_owner;
        let t = &reovim_terminal_transport;
        aucmd_prepbuf(aco, buf);
        if !read::<Terminal>(term, h.sb).is_null() {
            cells::reovim_terminal_refresh_scrollback(term, buf);
        } else {
            debug_assert!(read::<i32>(term, t.start) >= 0);
        }
        cells::reovim_terminal_refresh_screen(term, buf);
        write(buf, h.locked, read::<i32>(buf, h.locked) + 1);
        set_option_value(
            h.opt_idx,
            OptionValue {
                kind: h.string_kind,
                data: OptionData {
                    string: OptionString {
                        data: c"terminal".as_ptr().cast_mut().cast(),
                        size: 8,
                    },
                },
            },
            h.local,
        );
        write(buf, h.locked, read::<i32>(buf, h.locked) - 1);
        let name = read::<*const u8>(buf, h.ffname);
        if !name.is_null() {
            requests::reovim_terminal_buf_set_term_title(
                buf,
                name,
                CStr::from_ptr(name.cast()).to_bytes().len(),
            );
        }
        write(curwin, h.scb, 0i32);
        write(curwin, h.crb, 0i32);
        write(curwin, h.cursor, [1i32, 0, 0]);
        apply_autocmds(h.open, ptr::null(), ptr::null(), false, buf);
        aucmd_restbuf(aco);
        if (*slot).is_null() || reovim_terminal_buf(term) == 0 {
            return;
        }
        if !cells::reovim_term_may_alloc_scrollback(term, buf) {
            std::process::abort();
        }
        let state = vterm_obtain_state(vt(term));
        for i in 0..16 {
            let mut key = *b"terminal_color_00\0";
            let n = if i < 10 {
                key[15] = b'0' + i;
                16
            } else {
                key[15] = b'1';
                key[16] = b'0' + i - 10;
                17
            };
            key[n] = 0;
            let name = reovim_terminal_get_config_string(buf, key.as_ptr());
            if !name.is_null() {
                let mut index = 0;
                let rgb = name_to_color(name, &raw mut index);
                if rgb != -1 {
                    let color = [0, (rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8];
                    vterm_state_set_palette_color(state, i.into(), &raw const color);
                    *term.byte_add(h.colors).cast::<bool>().add(i.into()) = true;
                }
                reovim_xfree(name.cast(), &raw const reovim_allocation_host);
            }
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_destroy(slot: *mut Terminal) {
    unsafe {
        let term = *slot;
        let h = &reovim_terminal_owner;
        let t = &reovim_terminal_transport;
        let buf = reovim_api_helpers_host.find_buffer(reovim_terminal_buf(term));
        if !buf.is_null() {
            write(term, t.buf_handle, 0i32);
            write(buf, t.buf_term, ptr::null_mut::<c_void>());
        }
        if read::<usize>(term, h.refcount) != 0 {
            return;
        }
        let mut key = term;
        let size = mem::size_of::<Terminal>();
        if maps::reovim_set_has(
            h.dirty,
            (&raw const key).cast(),
            size,
            h.kind,
            &raw const reovim_array_host,
        ) {
            block_autocmds();
            refresh::reovim_terminal_refresh_terminal(term);
            unblock_autocmds();
            maps::reovim_mh_delete(
                h.dirty,
                (&raw mut key).cast(),
                size,
                h.kind,
                &raw const reovim_array_host,
            );
        }
        let rows: *mut Terminal = read(term, h.sb);
        for i in 0..read::<usize>(term, h.current_rows) {
            reovim_xfree(*rows.add(i), &raw const reovim_allocation_host);
        }
        for off in [h.sb, h.title, h.selection_buf] {
            reovim_xfree(read(term, off), &raw const reovim_allocation_host);
        }
        for off in [h.selection, h.request] {
            reovim_xfree(
                (*term.byte_add(off).cast::<Builder>()).items.cast(),
                &raw const reovim_allocation_host,
            );
        }
        vterm_free(vt(term));
        q::reovim_multiqueue_free(read(term, h.pending), &raw const reovim_allocation_host);
        reovim_xfree(term, &raw const reovim_allocation_host);
        *slot = ptr::null_mut();
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_close(
    slot: *mut Terminal,
    status: i32,
    save: Terminal,
    free_all: bool,
) {
    unsafe {
        let term = *slot;
        let h = &reovim_terminal_owner;
        let t = &reovim_terminal_transport;
        if free_all {
            reovim_terminal_destroy(slot);
            return;
        }
        if read::<bool>(term, h.destroy) {
            return;
        }
        let buf = reovim_api_helpers_host.find_buffer(reovim_terminal_buf(term));
        let only_destroy = !reovim_terminal_running(term);
        if !only_destroy {
            if !exiting {
                block_autocmds();
                refresh::reovim_terminal_refresh_terminal(term);
                unblock_autocmds();
            }
            write(term, t.closed, true);
        }
        let mut pos = if buf.is_null() {
            0
        } else {
            read::<i32>(buf, h.buf_lines) - 1
        };
        if status == -1 || exiting {
            write(term, t.buf_handle, 0i32);
            if !buf.is_null() {
                write(buf, t.buf_term, ptr::null_mut::<c_void>());
            }
            if read::<usize>(term, h.refcount) == 0 {
                write(term, h.destroy, true);
                read::<unsafe extern "C" fn(Terminal)>(term, h.close)(read(term, t.data));
            }
        } else if !only_destroy {
            let mut win = firstwin;
            while !win.is_null() {
                if read::<Terminal>(win, h.win_buf) == buf {
                    write(win, h.status, true);
                }
                win = read(win, h.win_next);
            }
            pos = pos.min(cells::reovim_terminal_row_to_linenr(
                term,
                read(term, h.cursor_row),
            ));
        }
        if only_destroy || buf.is_null() || is_autocmd_blocked() {
            return;
        }
        let dict = get_v_event(save);
        tv_dict_add_nr(dict, c"status".as_ptr().cast(), 6, i64::from(status));
        tv_dict_set_keys_readonly(dict);
        let mut pair = requests::pair(c"pos", requests::integer(pos.into()));
        let mut data = ApiObject {
            kind: 6,
            data: ApiData {
                dict: ApiDict {
                    size: 1,
                    capacity: 1,
                    items: &raw mut pair,
                },
            },
        };
        apply_autocmds_group(
            h.close_event,
            ptr::null(),
            ptr::null(),
            status >= 0,
            h.group,
            buf,
            ptr::null_mut(),
            &raw mut data,
        );
        restore_v_event(dict, save);
    }
}
