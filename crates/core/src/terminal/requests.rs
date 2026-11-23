//! Collect libvterm string fragments and deliver terminal requests after scrollback refresh.
use super::*;
use crate::{
    allocation::{reovim_xfree, reovim_xmalloc, reovim_xmemdup, reovim_xmemdupz},
    decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair},
    value::Value,
};
use core::ffi::CStr;

#[repr(C)]
struct Requests {
    buffer: usize,
    terminator: usize,
    pending: usize,
    events: usize,
    cursor_row: usize,
    cursor_col: usize,
    deleted: usize,
    refcount: usize,
    destroy: usize,
    close: usize,
    selection: usize,
    event: i32,
    vvar: i32,
    group: i32,
    primary: i32,
    set_uri: unsafe extern "C" fn(Terminal, i32),
}
unsafe extern "C" {
    static reovim_terminal_requests: Requests;
    fn has_event(event: i32) -> bool;
    fn set_vim_var_string(index: i32, value: *const u8, len: isize);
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
    fn hl_add_url(id: i32, url: *const u8) -> i32;
    fn tv_list_alloc(size: isize) -> Terminal;
    fn tv_list_append_string(list: Terminal, bytes: *const u8, len: isize);
    fn tv_list_append_list(list: Terminal, item: Terminal);
    fn eval_call_provider(
        name: *const u8,
        method: *const u8,
        args: Terminal,
        discard: bool,
    ) -> Value;
}
unsafe fn queue(q: *mut Queue, handler: unsafe extern "C" fn(*mut Terminal), args: &[Terminal]) {
    let mut argv = [ptr::null_mut(); 10];
    argv[..args.len()].copy_from_slice(args);
    unsafe {
        reovim_multiqueue_put_event(
            q,
            Event {
                handler: Some(handler),
                argv,
            },
            &raw const reovim_allocation_host,
        );
    }
}
fn obj_string(data: *const u8, len: usize) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: data.cast_mut(),
                size: len,
            },
        },
    }
}
pub(super) fn pair(name: &'static CStr, value: ApiObject) -> ApiPair {
    ApiPair {
        key: ApiString {
            data: name.as_ptr().cast_mut().cast(),
            size: name.to_bytes().len(),
        },
        value,
    }
}
pub(super) fn integer(value: i64) -> ApiObject {
    ApiObject {
        kind: 2,
        data: ApiData { integer: value },
    }
}
unsafe fn fire(
    term: Terminal,
    buf: Terminal,
    seq: *const u8,
    len: usize,
    row: i64,
    col: i64,
    bel: bool,
) {
    unsafe {
        let h = &reovim_terminal_requests;
        let mut cursor = [integer(row), integer(col)];
        let bytes = if bel { c"\x07" } else { c"\x1b\\" };
        let mut items = [
            pair(c"sequence", obj_string(seq, len)),
            pair(
                c"cursor",
                ApiObject {
                    kind: 5,
                    data: ApiData {
                        array: ApiArray {
                            size: 2,
                            capacity: 2,
                            items: cursor.as_mut_ptr(),
                        },
                    },
                },
            ),
            pair(
                c"terminator",
                obj_string(bytes.as_ptr().cast(), bytes.to_bytes().len()),
            ),
        ];
        let mut data = ApiObject {
            kind: 6,
            data: ApiData {
                dict: ApiDict {
                    size: 3,
                    capacity: 3,
                    items: items.as_mut_ptr(),
                },
            },
        };
        write(term, h.refcount, read::<usize>(term, h.refcount) + 1);
        apply_autocmds_group(
            h.event,
            ptr::null(),
            ptr::null(),
            true,
            h.group,
            buf,
            ptr::null_mut(),
            &raw mut data,
        );
        write(term, h.refcount, read::<usize>(term, h.refcount) - 1);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_emit_termrequest(argv: *mut Terminal) {
    unsafe {
        let h = &reovim_terminal_requests;
        let t = &reovim_terminal_transport;
        let args = slice::from_raw_parts(argv, 8);
        let seq = args[1].cast::<u8>();
        let len = args[2] as usize;
        let pending = args[3].cast::<Builder>();
        let buf = reovim_api_helpers_host.find_buffer(args[0] as isize as i32);
        let term = if buf.is_null() {
            ptr::null_mut()
        } else {
            read::<Terminal>(buf, t.buf_term)
        };
        if term.is_null() {
            reovim_xfree(seq.cast(), &raw const reovim_allocation_host);
            reovim_xfree((*pending).items.cast(), &raw const reovim_allocation_host);
            reovim_xfree(pending.cast(), &raw const reovim_allocation_host);
            return;
        }
        if read::<i32>(term, h.pending) > 0 {
            queue(read(term, h.events), reovim_terminal_emit_termrequest, args);
            return;
        }
        set_vim_var_string(h.vvar, seq, len as isize);
        let diff = read::<usize>(term, h.deleted).wrapping_sub(args[6] as usize) as i64;
        fire(
            term,
            buf,
            seq,
            len,
            (args[4] as isize as i32 as i64).wrapping_sub(diff),
            args[5] as isize as i32 as i64,
            args[7].is_null(),
        );
        reovim_xfree(seq.cast(), &raw const reovim_allocation_host);
        let saved = read::<*mut Builder>(term, t.pending_send);
        write(term, t.pending_send, ptr::null_mut::<Builder>());
        if (*pending).size != 0 {
            reovim_terminal_send(term, (*pending).items, (*pending).size);
            reovim_xfree((*pending).items.cast(), &raw const reovim_allocation_host);
        }
        if saved != pending {
            write(term, t.pending_send, saved);
        }
        reovim_xfree(pending.cast(), &raw const reovim_allocation_host);
        if reovim_terminal_buf(term) == 0 && read::<usize>(term, h.refcount) == 0 {
            write(term, h.destroy, true);
            read::<unsafe extern "C" fn(Terminal)>(term, h.close)(read(term, t.data));
        }
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_schedule_termrequest(term: Terminal) {
    unsafe {
        let h = &reovim_terminal_requests;
        let t = &reovim_terminal_transport;
        let pending = reovim_xmalloc(
            core::mem::size_of::<Builder>(),
            &raw const reovim_allocation_host,
        )
        .cast::<Builder>();
        pending.write(Builder {
            size: 0,
            capacity: 0,
            items: ptr::null_mut(),
        });
        write(term, t.pending_send, pending);
        let line = super::cells::reovim_terminal_row_to_linenr(term, read(term, h.cursor_row));
        let b = term.byte_add(h.buffer).cast::<Builder>();
        queue(
            *t.events,
            reovim_terminal_emit_termrequest,
            &[
                reovim_terminal_buf(term) as isize as Terminal,
                reovim_xmemdup(
                    (*b).items.cast(),
                    (*b).size,
                    &raw const reovim_allocation_host,
                ),
                (*b).size as Terminal,
                pending.cast(),
                line as isize as Terminal,
                read::<i32>(term, h.cursor_col) as isize as Terminal,
                read::<usize>(term, h.deleted) as Terminal,
                read::<i32>(term, h.terminator) as isize as Terminal,
            ],
        );
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_parse_osc8(data: *const u8, attr: *mut i32) -> i32 {
    unsafe {
        let text = CStr::from_ptr(data.cast()).to_bytes();
        let Some(i) = text.iter().position(|&v| v == b';') else {
            return 0;
        };
        *attr = if i + 1 == text.len() {
            0
        } else {
            hl_add_url(0, data.add(i + 1))
        };
        1
    }
}
#[derive(Clone, Copy)]
enum Request {
    Osc(i32),
    Dcs(*const u8, usize),
    Apc,
}
unsafe fn collect(
    kind: Request,
    term: Terminal,
    data: *const u8,
    len: usize,
    initial: bool,
    last: bool,
    end: i32,
) -> i32 {
    unsafe {
        let h = &reovim_terminal_requests;
        if data.is_null() || (len == 0 && !matches!(kind, Request::Dcs(..))) {
            return 0;
        }
        if matches!(kind,Request::Dcs(ptr,_) if ptr.is_null()) {
            return 0;
        }
        if !matches!(kind, Request::Osc(8)) && !has_event(h.event) {
            return 1;
        }
        let buf = term.byte_add(h.buffer).cast::<Builder>();
        if initial {
            (*buf).size = 0;
            match kind {
                Request::Osc(n) => {
                    let start = format!("\x1b]{n};");
                    append(buf, start.as_ptr(), start.len());
                }
                Request::Dcs(p, n) => {
                    append(buf, b"\x1bP".as_ptr(), 2);
                    let cmd = slice::from_raw_parts(p, n);
                    append(buf, p, cmd.iter().position(|x| *x == 0).unwrap_or(n));
                }
                Request::Apc => append(buf, b"\x1b_".as_ptr(), 2),
            }
        }
        append(buf, data, len);
        if last {
            write(term, h.terminator, end);
            if !matches!(kind, Request::Osc(_)) || has_event(h.event) {
                reovim_terminal_schedule_termrequest(term);
            }
            if matches!(kind, Request::Osc(8)) {
                append(buf, c"".as_ptr().cast(), 1);
                let mut attr = 0;
                if reovim_terminal_parse_osc8((*buf).items.add(4), &raw mut attr) != 0 {
                    (h.set_uri)(vterm_obtain_state(vt(term)), attr);
                }
            }
        }
        1
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_on_osc(
    command: i32,
    p: *const u8,
    len: usize,
    initial: bool,
    last: bool,
    end: i32,
    term: Terminal,
) -> i32 {
    unsafe { collect(Request::Osc(command), term, p, len, initial, last, end) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_on_dcs(
    command: *const u8,
    n: usize,
    p: *const u8,
    len: usize,
    initial: bool,
    last: bool,
    end: i32,
    term: Terminal,
) -> i32 {
    unsafe { collect(Request::Dcs(command, n), term, p, len, initial, last, end) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_terminal_on_apc(
    p: *const u8,
    len: usize,
    initial: bool,
    last: bool,
    end: i32,
    term: Terminal,
) -> i32 {
    unsafe { collect(Request::Apc, term, p, len, initial, last, end) }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_clipboard_set(argv: *mut Terminal) {
    unsafe {
        let reg = if *argv as isize as i32 == reovim_terminal_requests.primary {
            b'*'
        } else {
            b'+'
        };
        let data = (*argv.add(1)).cast::<u8>();
        let lines = tv_list_alloc(-3);
        let bytes = CStr::from_ptr(data.cast()).to_bytes();
        for line in bytes.split(|&b| b == b'\n') {
            tv_list_append_string(lines, line.as_ptr(), line.len() as isize);
        }
        reovim_xfree(data.cast(), &raw const reovim_allocation_host);
        let args = tv_list_alloc(3);
        tv_list_append_list(args, lines);
        tv_list_append_string(args, b"v".as_ptr(), 1);
        tv_list_append_string(args, &raw const reg, 1);
        eval_call_provider(
            c"clipboard".as_ptr().cast(),
            c"set".as_ptr().cast(),
            args,
            true,
        );
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_selection_set(
    mask: i32,
    p: *const u8,
    len: usize,
    initial: bool,
    last: bool,
    term: Terminal,
) -> i32 {
    unsafe {
        let b = term
            .byte_add(reovim_terminal_requests.selection)
            .cast::<Builder>();
        if initial {
            (*b).size = 0;
        }
        append(b, p, len);
        if last {
            let data = reovim_xmemdupz(
                (*b).items.cast(),
                (*b).size,
                &raw const reovim_allocation_host,
            );
            queue(
                *reovim_terminal_transport.events,
                reovim_term_clipboard_set,
                &[mask as isize as Terminal, data.cast()],
            );
        }
        1
    }
}
#[repr(C)]
struct Properties {
    alt: usize,
    visible: usize,
    forward: usize,
    blink: usize,
    shape: usize,
    pending: usize,
    theme: usize,
    sync: usize,
    title: usize,
    len: usize,
    capacity: usize,
    locked: usize,
    vars: usize,
    invalidate: unsafe extern "C" fn(Terminal, i32, i32),
}
unsafe extern "C" {
    static reovim_terminal_properties: Properties;
    fn dict_set_var(
        dict: Terminal,
        key: ApiString,
        value: ApiObject,
        del: bool,
        retval: bool,
        arena: Terminal,
        error: *mut crate::decoration::ApiError,
    ) -> ApiObject;
    fn api_clear_error(error: *mut crate::decoration::ApiError);
    fn status_redraw_buf(buf: Terminal);
}
#[unsafe(no_mangle)]
pub(super) unsafe extern "C" fn reovim_terminal_buf_set_term_title(
    buf: Terminal,
    title: *const u8,
    len: usize,
) {
    if buf.is_null() {
        return;
    }
    unsafe {
        let h = &reovim_terminal_properties;
        let key = c"term_title";
        let mut err = crate::decoration::ApiError {
            kind: -1,
            message: ptr::null_mut(),
        };
        write(buf, h.locked, read::<i32>(buf, h.locked) + 1);
        dict_set_var(
            read(buf, h.vars),
            ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            },
            obj_string(title, len),
            false,
            false,
            ptr::null_mut(),
            &raw mut err,
        );
        write(buf, h.locked, read::<i32>(buf, h.locked) - 1);
        api_clear_error(&raw mut err);
        status_redraw_buf(buf);
    }
}
#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_term_settermprop(
    prop: i32,
    value: i32,
    p: *const u8,
    len: usize,
    first: bool,
    last: bool,
    term: Terminal,
) -> i32 {
    unsafe {
        let h = &reovim_terminal_properties;
        match prop {
            1 => {
                write(term, h.visible, value != 0);
                (h.invalidate)(term, -1, -1);
            }
            2 => {
                write(term, h.blink, value != 0);
                write(term, h.pending, true);
                (h.invalidate)(term, -1, -1);
            }
            3 => write(term, h.alt, value != 0),
            4 => {
                let buf = reovim_api_helpers_host.find_buffer(reovim_terminal_buf(term));
                if first && last {
                    reovim_terminal_buf_set_term_title(buf, p, len);
                    return 1;
                }
                if first {
                    let capacity = len.max(1024);
                    write(term, h.len, 0usize);
                    write(term, h.capacity, capacity);
                    write(
                        term,
                        h.title,
                        reovim_xmalloc(capacity, &raw const reovim_allocation_host),
                    );
                }
                let used: usize = read(term, h.len);
                let required = used + len;
                let capacity: usize = read(term, h.capacity);
                if required > capacity {
                    let next = required.max(capacity * 2);
                    write(term, h.capacity, next);
                    write(
                        term,
                        h.title,
                        reovim_xrealloc(
                            read(term, h.title),
                            next,
                            &raw const reovim_allocation_host,
                        ),
                    );
                }
                let title = read::<*mut u8>(term, h.title);
                if len != 0 {
                    ptr::copy_nonoverlapping(p, title.add(used), len);
                }
                write(term, h.len, required);
                if last {
                    reovim_terminal_buf_set_term_title(buf, title, required);
                    reovim_xfree(title.cast(), &raw const reovim_allocation_host);
                    write(term, h.title, ptr::null_mut::<u8>());
                }
            }
            7 => {
                write(term, h.shape, value);
                write(term, h.pending, true);
                (h.invalidate)(term, -1, -1);
            }
            8 => write(term, h.forward, value != 0),
            10 => write(term, h.theme, value != 0),
            11 => {
                write(term, h.sync, value != 0);
                if value == 0 {
                    write(term, reovim_terminal_transport.sync_pending, true);
                }
            }
            _ => return 0,
        }
        1
    }
}
