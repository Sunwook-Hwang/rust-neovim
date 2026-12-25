//! Collect libvterm string fragments and deliver terminal requests after scrollback refresh.
use super::*;
use crate::{
    api::{helpers::clear_error_ref, variables::Variables},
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
use reovim_state::typed_refs::LiveBuffer;

mod sealed {
    use super::Terminal;
    use core::marker::PhantomData;

    /// Proof-carrying handle to a live main-thread `TermData` instance.
    #[derive(Clone, Copy)]
    pub(in crate::terminal) struct LiveTerminal<'a> {
        raw: Terminal,
        _life: PhantomData<&'a ()>,
    }

    impl<'a> LiveTerminal<'a> {
        /// # Safety
        /// `raw` must point to a live `TermData` on the main editor thread for `'a`.
        pub(in crate::terminal) unsafe fn from_raw(raw: Terminal) -> Self {
            Self {
                raw,
                _life: PhantomData,
            }
        }

        #[inline]
        pub(in crate::terminal) fn as_ptr(self) -> Terminal {
            self.raw
        }

        /// Private to this module: only `TermRetainGuard` pairs the two updates.
        #[inline]
        fn adjust_refcount(self, delta: isize) {
            let off = super::retired::requests().refcount;
            // SAFETY: `self` is a proof-carrying live main-thread `TermData` handle;
            // `off` is its `refcount` field.
            unsafe {
                super::write(
                    self.raw,
                    off,
                    super::read::<usize>(self.raw, off).wrapping_add_signed(delta),
                );
            }
        }
    }

    /// RAII refcount guard keeping a `TermData` alive across autocmds and event dispatch.
    pub(in crate::terminal) struct TermRetainGuard<'a>(LiveTerminal<'a>);

    impl<'a> TermRetainGuard<'a> {
        pub(in crate::terminal) fn new(term: LiveTerminal<'a>) -> Self {
            term.adjust_refcount(1);
            Self(term)
        }
    }

    impl Drop for TermRetainGuard<'_> {
        fn drop(&mut self) {
            self.0.adjust_refcount(-1);
        }
    }
}

pub(super) use sealed::{LiveTerminal, TermRetainGuard};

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
fn obj_string(data: &[u8]) -> ApiObject {
    ApiObject {
        kind: 4,
        data: ApiData {
            string: ApiString {
                data: data.as_ptr().cast_mut(),
                size: data.len(),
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
fn fire(term: LiveTerminal<'_>, buf: LiveBuffer<'_>, seq: &[u8], row: i64, col: i64, bel: bool) {
    let h = retired::requests();
    let mut cursor = [integer(row), integer(col)];
    let bytes = if bel { c"\x07" } else { c"\x1b\\" };
    let mut items = [
        pair(c"sequence", obj_string(seq)),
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
        pair(c"terminator", obj_string(bytes.to_bytes())),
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
    let _retain = TermRetainGuard::new(term);
    // SAFETY: `term` is retained by `_retain`, `buf` is a proof-carrying live main-thread handle,
    // and `items`/`cursor` outlive the synchronous `apply_autocmds_group` call.
    unsafe {
        crate::autocmd::apply_autocmds_group(
            h.event,
            ptr::null(),
            ptr::null(),
            true,
            h.group,
            buf.as_ptr(),
            ptr::null_mut(),
            &raw mut data,
        );
    }
}
unsafe extern "C" fn reovim_terminal_emit_termrequest(argv: *mut Terminal) {
    unsafe {
        let h = retired::requests();
        let t = retired::transport();
        let args = slice::from_raw_parts(argv, 7);
        let seq_ptr = args[1].cast::<Vec<u8>>();
        let pending = args[2].cast::<Vec<u8>>();
        let buf = crate::api::helpers::find_buffer(args[0] as isize as i32);
        let Some(live_buf) = LiveBuffer::from_raw(buf) else {
            drop(Box::from_raw(seq_ptr));
            drop(Box::from_raw(pending));
            return;
        };
        let term = read::<Terminal>(live_buf.as_ptr(), t.buf_term);
        if term.is_null() {
            drop(Box::from_raw(seq_ptr));
            drop(Box::from_raw(pending));
            return;
        }
        if read::<i32>(term, h.pending) > 0 {
            queue(read(term, h.events), reovim_terminal_emit_termrequest, args);
            return;
        }
        let seq = Box::from_raw(seq_ptr);
        set_vim_var_string(h.vvar, seq.as_ptr(), seq.len() as isize);
        let diff = read::<usize>(term, h.deleted).wrapping_sub(args[5] as usize) as i64;
        fire(
            LiveTerminal::from_raw(term),
            live_buf,
            &seq,
            (args[3] as isize as i32 as i64).wrapping_sub(diff),
            args[4] as isize as i32 as i64,
            args[6].is_null(),
        );
        drop(seq);
        let saved = read::<*mut Vec<u8>>(term, t.pending_send);
        write(term, t.pending_send, ptr::null_mut::<Vec<u8>>());
        let pending_buf = Box::from_raw(pending);
        if !pending_buf.is_empty() {
            reovim_terminal_send(LiveTerminal::from_raw(term), &pending_buf);
        }
        if saved != pending {
            write(term, t.pending_send, saved);
        }
        drop(pending_buf);
        if reovim_terminal_buf(term) == 0 && read::<usize>(term, h.refcount) == 0 {
            super::mode::close_terminal(LiveTerminal::from_raw(term));
        }
    }
}
fn schedule_termrequest(term: LiveTerminal<'_>) {
    let term = term.as_ptr();
    // SAFETY: `term` is a proof-carrying live main-thread `TermData` handle with initialized
    // request/transport fields and event queue.
    unsafe {
        let h = retired::requests();
        let t = retired::transport();
        let pending = Box::into_raw(Box::<Vec<u8>>::default());
        write(term, t.pending_send, pending);
        let line = super::cells::reovim_terminal_row_to_linenr(term, read(term, h.cursor_row));
        let b = &*term.byte_add(h.buffer).cast::<Vec<u8>>();
        let seq = Box::into_raw(Box::new(b.clone()));
        queue(
            *t.events,
            reovim_terminal_emit_termrequest,
            &[
                reovim_terminal_buf(term) as isize as Terminal,
                seq.cast(),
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
pub(super) enum Request<'a> {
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
pub(super) fn collect(
    kind: Request<'_>,
    term: LiveTerminal<'_>,
    data: &[u8],
    initial: bool,
    last: bool,
    end: i32,
    uri: &mut Option<i32>,
) -> i32 {
    let live = term;
    let term = live.as_ptr();
    // SAFETY: `live` is a proof-carrying live main-thread `TermData` handle with an initialized
    // `Vec<u8>` request buffer and request state; `url` is NUL-terminated inside `buf`.
    unsafe {
        let h = retired::requests();
        if data.is_empty() && !matches!(kind, Request::Dcs(..)) {
            return 0;
        }
        if !matches!(kind, Request::Osc(8)) && !has_event(h.event) {
            return 1;
        }
        let buf = &mut *term.byte_add(h.buffer).cast::<Vec<u8>>();
        if initial {
            buf.clear();
            match kind {
                Request::Osc(n) => {
                    let mut prefix_buf = [0u8; 24];
                    let start = format_osc_prefix(n, &mut prefix_buf);
                    buf.extend_from_slice(start);
                }
                Request::Dcs(cmd) => {
                    buf.extend_from_slice(b"\x1bP");
                    buf.extend_from_slice(dcs_command_prefix(cmd));
                }
                Request::Apc => buf.extend_from_slice(b"\x1b_"),
            }
        }
        buf.extend_from_slice(data);
        if last {
            write(term, h.terminator, end);
            if !matches!(kind, Request::Osc(_)) || has_event(h.event) {
                schedule_termrequest(live);
            }
            if matches!(kind, Request::Osc(8)) {
                buf.push(0);
                if buf.len() > 4 {
                    let payload = buf[4..].split(|&b| b == 0).next().unwrap_or(&[]);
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
unsafe extern "C" fn reovim_term_clipboard_set(argv: *mut Terminal) {
    unsafe {
        let reg = if *argv as isize as i32 == retired::requests().primary {
            b'*'
        } else {
            b'+'
        };
        let data = Box::from_raw((*argv.add(1)).cast::<Vec<u8>>());
        let lines = tv_list_alloc(-3);
        let bytes = data.split(|&b| b == 0).next().unwrap_or(&[]);
        for line in bytes.split(|&b| b == b'\n') {
            tv_list_append_string(lines, line.as_ptr(), line.len() as isize);
        }
        drop(data);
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
pub(super) fn reovim_term_selection_set(
    mask: i32,
    data: &[u8],
    initial: bool,
    last: bool,
    term: LiveTerminal<'_>,
) -> i32 {
    let term = term.as_ptr();
    // SAFETY: `term` is a proof-carrying live main-thread `TermData` handle with an initialized
    // `Vec<u8>` selection buffer and transport event queue.
    unsafe {
        let b = &mut *term
            .byte_add(retired::requests().selection)
            .cast::<Vec<u8>>();
        if initial {
            b.clear();
        }
        if !data.is_empty() {
            b.extend_from_slice(data);
        }
        if last {
            let data = Box::into_raw(Box::new(b.clone()));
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
    pub(super) locked: usize,
    pub(super) vars: usize,
    pub(super) invalidate: unsafe extern "C" fn(Terminal, i32, i32),
}
pub(super) unsafe fn reovim_terminal_buf_set_term_title(buf: Terminal, title: &[u8]) {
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
        if let Some(mut variables) = Variables::from_raw(read(buf, h.vars)) {
            let key = ApiString {
                data: key.as_ptr().cast_mut().cast(),
                size: key.to_bytes().len(),
            };
            variables.set(&key, obj_string(title), false, None, &mut err);
        }
        write(buf, h.locked, read::<i32>(buf, h.locked) - 1);
        clear_error_ref(&mut err);
        status_redraw_buf(reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf));
    }
}
pub(super) fn reovim_term_settermprop(
    prop: i32,
    value: i32,
    data: &[u8],
    first: bool,
    last: bool,
    term: LiveTerminal<'_>,
) -> i32 {
    let term = term.as_ptr();
    // SAFETY: `term` is a proof-carrying live main-thread `TermData` handle with initialized
    // property fields and title `Vec<u8>`.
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
                    reovim_terminal_buf_set_term_title(buf, data);
                    return 1;
                }
                let title = &mut *term.byte_add(h.title).cast::<Vec<u8>>();
                if first {
                    title.clear();
                }
                if !data.is_empty() {
                    title.extend_from_slice(data);
                }
                if last {
                    reovim_terminal_buf_set_term_title(buf, title);
                    title.clear();
                    title.shrink_to_fit();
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
