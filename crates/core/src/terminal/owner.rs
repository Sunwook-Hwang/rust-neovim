//! Allocate, attach and close terminal instances in the selected Neovim buffer.
use super::*;
use crate::{
    allocation::{xcalloc, xfree},
    api::{converter::direct::vim_to_object, helpers::api_free_object},
    autocmd::{
        context::{aucmd_prepbuf, aucmd_restbuf},
        dispatch::is_autocmd_blocked,
    },
    decoration::{ApiData, ApiDict, ApiObject},
    event::multiqueue as q,
    highlight_group::name_to_color,
    maps,
    options::{OptionData, OptionString, OptionValue, set_option_value},
    storage::{change::deleted_lines_buf, memline::ml_delete_buf},
    value::{
        expression::evaluator::{
            parser::direct::{get_v_event, restore_v_event},
            vars::get_globvar_dict,
        },
        tv_dict_add_nr, tv_dict_find, tv_dict_set_keys_readonly,
    },
};
use core::{ffi::CStr, mem};

#[repr(C)]
pub(super) struct Owner {
    pub(super) size: usize,
    pub(super) opts: usize,
    pub(super) opts_size: usize,
    pub(super) handle: usize,
    pub(super) buf_vars: usize,
    pub(super) buf_flags: usize,
    pub(super) buf_lines: usize,
    pub(super) locked: usize,
    pub(super) ffname: usize,
    pub(super) old_height: usize,
    pub(super) sb: usize,
    pub(super) current_rows: usize,
    pub(super) title: usize,
    pub(super) selection_buf: usize,
    pub(super) selection: usize,
    pub(super) request: usize,
    pub(super) pending: usize,
    pub(super) refcount: usize,
    pub(super) destroy: usize,
    pub(super) close: usize,
    pub(super) cursor_row: usize,
    pub(super) colors: usize,
    pub(super) win_buf: usize,
    pub(super) win_next: usize,
    pub(super) status: usize,
    pub(super) cursor: usize,
    pub(super) scb: usize,
    pub(super) crb: usize,
    pub(super) screen_cbs: Terminal,
    pub(super) fallback: Terminal,
    pub(super) select_cbs: Terminal,
    pub(super) shape: *mut crate::cursor::shape::Entry,
    pub(super) dirty: *mut maps::Set,
    pub(super) kind: u32,
    pub(super) opt_idx: i32,
    pub(super) local: i32,
    pub(super) string_kind: i32,
    pub(super) empty: i32,
    pub(super) damage: i32,
    pub(super) block: i32,
    pub(super) hor: i32,
    pub(super) ver: i32,
    pub(super) open: i32,
    pub(super) close_event: i32,
    pub(super) group: i32,
    pub(super) set_prop: unsafe extern "C" fn(Terminal, i32, i32),
}
unsafe extern "C" {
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
}
pub(super) unsafe extern "C" fn reovim_terminal_alloc(
    buf: Terminal,
    opts: Terminal,
    width: u16,
    height: u16,
) -> Terminal {
    unsafe {
        let h = retired::owner();
        let t = retired::transport();
        let term = xcalloc(1, h.size);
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
        let selection = xcalloc(1024, 1).cast::<u8>();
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
            q::reovim_multiqueue_new(None, ptr::null_mut(), crate::allocation::host()),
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
unsafe extern "C" fn reovim_terminal_get_config_string(buf: Terminal, key: *const u8) -> *mut u8 {
    unsafe {
        let h = retired::owner();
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
pub(super) unsafe extern "C" fn reovim_terminal_open(
    slot: *mut Terminal,
    buf: Terminal,
    aco: Terminal,
) {
    unsafe {
        let term = *slot;
        let h = retired::owner();
        let t = retired::transport();
        aucmd_prepbuf(aco.cast(), buf);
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
        crate::autocmd::apply_autocmds(h.open, ptr::null(), ptr::null(), false, buf);
        aucmd_restbuf(aco.cast());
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
                xfree(name.cast());
            }
        }
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_destroy(slot: *mut Terminal) {
    unsafe {
        let term = *slot;
        let h = retired::owner();
        let t = retired::transport();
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
            crate::garray::array_host(),
        ) {
            block_autocmds();
            refresh::reovim_terminal_refresh_terminal(term);
            unblock_autocmds();
            maps::reovim_mh_delete(
                h.dirty,
                (&raw mut key).cast(),
                size,
                h.kind,
                crate::garray::array_host(),
            );
        }
        let rows: *mut Terminal = read(term, h.sb);
        for i in 0..read::<usize>(term, h.current_rows) {
            xfree(*rows.add(i));
        }
        for off in [h.sb, h.title, h.selection_buf] {
            xfree(read(term, off));
        }
        for off in [h.selection, h.request] {
            xfree((*term.byte_add(off).cast::<Builder>()).items.cast());
        }
        vterm_free(vt(term));
        q::reovim_multiqueue_free(read(term, h.pending), crate::allocation::host());
        xfree(term);
        *slot = ptr::null_mut();
    }
}
pub(super) unsafe extern "C" fn reovim_terminal_close(
    slot: *mut Terminal,
    status: i32,
    save: Terminal,
    free_all: bool,
) {
    unsafe {
        let term = *slot;
        let h = retired::owner();
        let t = retired::transport();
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
        let dict = get_v_event(save.cast());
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
        crate::autocmd::apply_autocmds_group(
            h.close_event,
            ptr::null(),
            ptr::null(),
            status >= 0,
            h.group,
            buf,
            ptr::null_mut(),
            &raw mut data,
        );
        restore_v_event(dict, save.cast());
    }
}
