//! Collect libvterm string fragments and deliver terminal requests after scrollback refresh.
use super::*;
use crate::{
    allocation::{xfree, xmalloc, xmemdup, xmemdupz},
    api::helpers::{api_clear_error, dict_set_var},
    autocmd::dispatch::direct::has_event,
    decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair},
    highlight::core::abi::direct::hl_add_url,
    screen::status_redraw_buf,
    value::{
        expression::evaluator::{direct::set_vim_var_string, provider::direct::eval_call_provider},
        tv_list_alloc, tv_list_append_list, tv_list_append_string,
    },
};
use core::ffi::CStr;

#[repr(C)]
pub(super) struct Requests {
    pub(super) buffer: usize,
    pub(super) terminator: usize,
    pub(super) pending: usize,
    pub(super) events: usize,
    pub(super) cursor_row: usize,
    pub(super) cursor_col: usize,
    pub(super) deleted: usize,
    pub(super) refcount: usize,
    pub(super) destroy: usize,
    pub(super) close: usize,
    pub(super) selection: usize,
    pub(super) event: i32,
    pub(super) vvar: i32,
    pub(super) group: i32,
    pub(super) primary: i32,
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
        let h = retired::requests();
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
        crate::autocmd::apply_autocmds_group(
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
unsafe extern "C" fn reovim_terminal_emit_termrequest(argv: *mut Terminal) {
    unsafe {
        let h = retired::requests();
        let t = retired::transport();
        let args = slice::from_raw_parts(argv, 8);
        let seq = args[1].cast::<u8>();
        let len = args[2] as usize;
        let pending = args[3].cast::<Builder>();
        let buf = crate::api::helpers::find_buffer(args[0] as isize as i32);
        let term = if buf.is_null() {
            ptr::null_mut()
        } else {
            read::<Terminal>(buf, t.buf_term)
        };
        if term.is_null() {
            xfree(seq.cast());
            xfree((*pending).items.cast());
            xfree(pending.cast());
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
        xfree(seq.cast());
        let saved = read::<*mut Builder>(term, t.pending_send);
        write(term, t.pending_send, ptr::null_mut::<Builder>());
        if (*pending).size != 0 {
            reovim_terminal_send(term, (*pending).items, (*pending).size);
            xfree((*pending).items.cast());
        }
        if saved != pending {
            write(term, t.pending_send, saved);
        }
        xfree(pending.cast());
        if reovim_terminal_buf(term) == 0 && read::<usize>(term, h.refcount) == 0 {
            write(term, h.destroy, true);
            read::<unsafe extern "C" fn(Terminal)>(term, h.close)(read(term, t.data));
        }
    }
}
unsafe extern "C" fn reovim_terminal_schedule_termrequest(term: Terminal) {
    unsafe {
        let h = retired::requests();
        let t = retired::transport();
        let pending = xmalloc(core::mem::size_of::<Builder>()).cast::<Builder>();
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
                xmemdup((*b).items.cast(), (*b).size),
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
/// Parses an OSC 8 payload (`params;uri`), returning `Some(uri)` (empty slice clears the URL)
/// or `None` when the `;` separator is missing.
fn parse_osc8_uri(text: &[u8]) -> Option<&[u8]> {
    let sep = text.iter().position(|&v| v == b';')?;
    Some(&text[sep + 1..])
}

#[derive(Clone, Copy)]
enum Request<'a> {
    Osc(i32),
    Dcs(&'a [u8]),
    Apc,
}

/// Formats an OSC prefix (`\x1b]{n};`) into a stack buffer without heap allocation.
fn format_osc_prefix(n: i32, buf: &mut [u8; 24]) -> &[u8] {
    use core::fmt::Write;
    struct BufWriter<'a> {
        buf: &'a mut [u8],
        pos: usize,
    }
    impl Write for BufWriter<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let bytes = s.as_bytes();
            let avail = self.buf.len().saturating_sub(self.pos);
            let n = bytes.len().min(avail);
            self.buf[self.pos..self.pos + n].copy_from_slice(&bytes[..n]);
            self.pos += n;
            Ok(())
        }
    }
    let mut w = BufWriter { buf, pos: 0 };
    let _ = write!(w, "\x1b]{n};");
    let len = w.pos;
    &buf[..len]
}

/// Returns the DCS command slice truncated at its first NUL byte.
fn dcs_command_prefix(cmd: &[u8]) -> &[u8] {
    let len = cmd.iter().position(|&x| x == 0).unwrap_or(cmd.len());
    &cmd[..len]
}

/// Collects one string fragment. An OSC 8 hyperlink stores its URI attribute
/// in `uri`, for the emulator to set on the pen.
unsafe fn collect(
    kind: Request<'_>,
    term: Terminal,
    data: &[u8],
    initial: bool,
    last: bool,
    end: i32,
    uri: &mut Option<i32>,
) -> i32 {
    // SAFETY: `term` is a valid terminal handle with live `Builder` and request state.
    unsafe {
        let h = retired::requests();
        let (data, len) = (data.as_ptr(), data.len());
        if len == 0 && !matches!(kind, Request::Dcs(..)) {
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
                    let mut prefix_buf = [0u8; 24];
                    let start = format_osc_prefix(n, &mut prefix_buf);
                    append(buf, start.as_ptr(), start.len());
                }
                Request::Dcs(cmd) => {
                    append(buf, b"\x1bP".as_ptr(), 2);
                    let cmd_bytes = dcs_command_prefix(cmd);
                    append(buf, cmd_bytes.as_ptr(), cmd_bytes.len());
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
                if (*buf).size > 4 {
                    let payload = CStr::from_ptr((*buf).items.add(4).cast()).to_bytes();
                    if let Some(url) = parse_osc8_uri(payload) {
                        *uri = Some(if url.is_empty() {
                            0
                        } else {
                            hl_add_url(0, url.as_ptr())
                        });
                    }
                }
            }
        }
        1
    }
}
pub(super) unsafe fn reovim_terminal_on_osc(
    command: i32,
    p: &[u8],
    initial: bool,
    last: bool,
    end: i32,
    term: Terminal,
    uri: &mut Option<i32>,
) -> i32 {
    unsafe { collect(Request::Osc(command), term, p, initial, last, end, uri) }
}
pub(super) unsafe fn reovim_terminal_on_dcs(
    command: &[u8],
    p: &[u8],
    initial: bool,
    last: bool,
    end: i32,
    term: Terminal,
) -> i32 {
    unsafe {
        collect(
            Request::Dcs(command),
            term,
            p,
            initial,
            last,
            end,
            &mut None,
        )
    }
}
pub(super) unsafe fn reovim_terminal_on_apc(
    p: &[u8],
    initial: bool,
    last: bool,
    end: i32,
    term: Terminal,
) -> i32 {
    unsafe { collect(Request::Apc, term, p, initial, last, end, &mut None) }
}
unsafe extern "C" fn reovim_term_clipboard_set(argv: *mut Terminal) {
    unsafe {
        let reg = if *argv as isize as i32 == retired::requests().primary {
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
        xfree(data.cast());
        let args = tv_list_alloc(3);
        tv_list_append_list(args, lines);
        tv_list_append_string(args, b"v".as_ptr(), 1);
        tv_list_append_string(args, &raw const reg, 1);
        eval_call_provider(
            c"clipboard".as_ptr().cast_mut().cast(),
            c"set".as_ptr().cast_mut().cast(),
            args,
            true,
        );
    }
}
pub(super) unsafe extern "C" fn reovim_term_selection_set(
    mask: i32,
    p: *const u8,
    len: usize,
    initial: bool,
    last: bool,
    term: Terminal,
) -> i32 {
    unsafe {
        let b = term
            .byte_add(retired::requests().selection)
            .cast::<Builder>();
        if initial {
            (*b).size = 0;
        }
        append(b, p, len);
        if last {
            let data = xmemdupz((*b).items.cast(), (*b).size);
            queue(
                *retired::transport().events,
                reovim_term_clipboard_set,
                &[mask as isize as Terminal, data.cast()],
            );
        }
        1
    }
}
#[repr(C)]
pub(super) struct Properties {
    pub(super) alt: usize,
    pub(super) visible: usize,
    pub(super) forward: usize,
    pub(super) blink: usize,
    pub(super) shape: usize,
    pub(super) pending: usize,
    pub(super) theme: usize,
    pub(super) sync: usize,
    pub(super) title: usize,
    pub(super) len: usize,
    pub(super) capacity: usize,
    pub(super) locked: usize,
    pub(super) vars: usize,
    pub(super) invalidate: unsafe extern "C" fn(Terminal, i32, i32),
}
pub(super) unsafe extern "C" fn reovim_terminal_buf_set_term_title(
    buf: Terminal,
    title: *const u8,
    len: usize,
) {
    if buf.is_null() {
        return;
    }
    unsafe {
        let h = retired::properties();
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
pub(super) unsafe extern "C" fn reovim_term_settermprop(
    prop: i32,
    value: i32,
    p: *const u8,
    len: usize,
    first: bool,
    last: bool,
    term: Terminal,
) -> i32 {
    unsafe {
        let h = retired::properties();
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
                let buf = crate::api::helpers::find_buffer(reovim_terminal_buf(term));
                if first && last {
                    reovim_terminal_buf_set_term_title(buf, p, len);
                    return 1;
                }
                if first {
                    let capacity = len.max(1024);
                    write(term, h.len, 0usize);
                    write(term, h.capacity, capacity);
                    write(term, h.title, xmalloc(capacity));
                }
                let used: usize = read(term, h.len);
                let required = used + len;
                let capacity: usize = read(term, h.capacity);
                if required > capacity {
                    let next = required.max(capacity * 2);
                    write(term, h.capacity, next);
                    write(term, h.title, xrealloc(read(term, h.title), next));
                }
                let title = read::<*mut u8>(term, h.title);
                let cap = read::<usize>(term, h.capacity);
                if len != 0 {
                    let chunk = core::slice::from_raw_parts(p, len);
                    core::slice::from_raw_parts_mut(title, cap)[used..required]
                        .copy_from_slice(chunk);
                }
                write(term, h.len, required);
                if last {
                    reovim_terminal_buf_set_term_title(buf, title, required);
                    xfree(title.cast());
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
                    write(term, retired::transport().sync_pending, true);
                }
            }
            _ => return 0,
        }
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_osc8_uri_extracts_url_or_clear() {
        assert_eq!(
            parse_osc8_uri(b"id=1;https://example.com"),
            Some(&b"https://example.com"[..])
        );
        assert_eq!(parse_osc8_uri(b";https://a.b"), Some(&b"https://a.b"[..]));
        assert_eq!(parse_osc8_uri(b";"), Some(&b""[..]));
        assert_eq!(parse_osc8_uri(b"id=1;"), Some(&b""[..]));
        assert_eq!(parse_osc8_uri(b"no-semicolon"), None);
        assert_eq!(parse_osc8_uri(b""), None);
    }

    #[test]
    fn format_osc_prefix_and_dcs_command_prefix() {
        let mut buf = [0u8; 24];
        assert_eq!(format_osc_prefix(8, &mut buf), b"\x1b]8;");
        assert_eq!(format_osc_prefix(52, &mut buf), b"\x1b]52;");
        assert_eq!(format_osc_prefix(-1, &mut buf), b"\x1b]-1;");

        assert_eq!(dcs_command_prefix(b"$q\0ignored"), b"$q");
        assert_eq!(dcs_command_prefix(b"+q"), b"+q");
        assert_eq!(dcs_command_prefix(b"\0"), b"");
    }
}
