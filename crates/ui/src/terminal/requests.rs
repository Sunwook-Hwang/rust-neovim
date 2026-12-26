//! Collect libvterm string fragments and deliver terminal requests after scrollback refresh.
use super::*;
use super::{
    record::{TermData, TermRetainGuard},
    retired::{AUGROUP_ALL, EVENT_TERMREQUEST, VTERM_SELECTION_PRIMARY, VV_TERMREQUEST},
};
use crate::{
    api::{helpers::clear_error_ref, variables::Variables},
    autocmd::dispatch::direct::has_event,
    decoration::{ApiArray, ApiData, ApiDict, ApiObject, ApiPair},
    highlight::core::abi::direct::hl_add_url,
    screen::status_redraw_buf,
    value::expression::evaluator::{
        direct::set_vim_var_string, provider::direct::eval_call_provider,
    },
};
use core::{cell::RefCell, ffi::CStr};
use reovim_base::{
    buffer_store::BufferNumber,
    typed_refs::{LiveBuffer, LiveBufferMut, buf},
};
use std::{collections::VecDeque, rc::Rc};

/// What a TermRequest autocommand answers, kept back until the request itself was handled.
pub(super) type Reply = Rc<RefCell<Vec<u8>>>;

/// A sequence of the job that waits for its TermRequest event.
pub(super) struct TermRequest {
    buf_handle: i32,
    sequence: Vec<u8>,
    reply: Reply,
    /// The cursor when the sequence came: buffer line and column, and the rows deleted until then.
    line: i32,
    col: i32,
    deleted: usize,
    terminator: i32,
}

/// Work of a terminal for the main loop.
pub(super) enum MainWork {
    Request(TermRequest),
    /// OSC 52: the selection mask and the text.
    SetClipboard(i32, Vec<u8>),
    /// A synchronized update ended in the terminal of this buffer.
    SyncFlush(i32),
}

thread_local! {
    /// One entry for each [`run_main_work`] event in the main queue, in the same order.
    static MAIN_WORK: RefCell<VecDeque<MainWork>> = const { RefCell::new(VecDeque::new()) };
}

pub(super) fn post(work: MainWork) {
    MAIN_WORK.with_borrow_mut(|queue| queue.push_back(work));
    refresh::put_event(refresh::EventQueue::Main, run_main_work);
}

extern "C" fn run_main_work(_argv: *mut *mut c_void) {
    match MAIN_WORK.with_borrow_mut(VecDeque::pop_front) {
        Some(MainWork::Request(request)) => emit_termrequest(request),
        Some(MainWork::SetClipboard(mask, text)) => set_clipboard(mask, &text),
        Some(MainWork::SyncFlush(buf_handle)) => refresh::flush_sync(buf_handle),
        None => {}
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
fn fire(term: &TermData, buf: LiveBuffer<'_>, seq: &[u8], row: i64, col: i64, bel: bool) {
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
            EVENT_TERMREQUEST,
            ptr::null(),
            ptr::null(),
            true,
            AUGROUP_ALL,
            buf.as_ptr(),
            ptr::null_mut(),
            &raw mut data,
        );
    }
}
fn emit_termrequest(request: TermRequest) {
    let Some(buffer) = BufferNumber::from(request.buf_handle).get() else {
        return;
    };
    let Some(term) = record::find(buffer.read(buf::TERMINAL)) else {
        return;
    };
    if term.sb_pending.get() > 0 {
        term.pending_requests.borrow_mut().push(request);
        return;
    }
    let TermRequest {
        sequence, reply, ..
    } = &request;
    // SAFETY: the callee copies the text of the slice.
    unsafe { set_vim_var_string(VV_TERMREQUEST, sequence.as_ptr(), sequence.len() as isize) };
    let diff = term.sb_deleted.get().wrapping_sub(request.deleted) as i64;
    fire(
        &term,
        buffer,
        sequence,
        i64::from(request.line).wrapping_sub(diff),
        i64::from(request.col),
        request.terminator == 0,
    );
    let saved = term.pending_send.take();
    let answer = reply.take();
    if !answer.is_empty() {
        reovim_terminal_send(&term, &answer);
    }
    if !saved.as_ref().is_some_and(|saved| Rc::ptr_eq(saved, reply)) {
        term.pending_send.replace(saved);
    }
    // The buffer was closed by the autocommand.
    if term.buf_handle.get() == 0 && !term.is_retained() {
        term.close_job();
    }
}
fn schedule_termrequest(term: &TermData, sequence: &[u8]) {
    let reply = Reply::default();
    term.pending_send.replace(Some(Rc::clone(&reply)));
    let cursor = term.cursor.get();
    post(MainWork::Request(TermRequest {
        buf_handle: term.buf_handle.get(),
        sequence: sequence.to_vec(),
        reply,
        line: super::cells::reovim_terminal_row_to_linenr(term, cursor.row),
        col: cursor.col,
        deleted: term.sb_deleted.get(),
        terminator: term.termrequest_terminator.get(),
    }));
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
    term: &TermData,
    data: &[u8],
    initial: bool,
    last: bool,
    end: i32,
    uri: &mut Option<i32>,
) -> i32 {
    if data.is_empty() && !matches!(kind, Request::Dcs(..)) {
        return 0;
    }
    if !matches!(kind, Request::Osc(8)) && !has_event(EVENT_TERMREQUEST) {
        return 1;
    }
    let mut buf = term.termrequest_buffer.borrow_mut();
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
        term.termrequest_terminator.set(end);
        if !matches!(kind, Request::Osc(_)) || has_event(EVENT_TERMREQUEST) {
            schedule_termrequest(term, &buf);
        }
        if matches!(kind, Request::Osc(8)) {
            buf.push(0);
            if buf.len() > 4
                && let Ok(payload) = CStr::from_bytes_until_nul(&buf[4..])
                && let Some(url) = parse_osc8_uri(payload.to_bytes())
            {
                *uri = Some(if url.is_empty() {
                    0
                } else {
                    // SAFETY: `url` is the end of `payload`, so the NUL follows it.
                    unsafe { hl_add_url(0, url.as_ptr()) }
                });
            }
        }
    }
    1
}
fn set_clipboard(mask: i32, text: &[u8]) {
    let reg = if mask == VTERM_SELECTION_PRIMARY {
        b'*'
    } else {
        b'+'
    };
    let lines = crate::value::List::alloc_new(-3);
    let bytes = text.split(|&b| b == 0).next().unwrap_or(&[]);
    for line in bytes.split(|&b| b == b'\n') {
        lines.append_bytes(line);
    }
    let args = crate::value::List::alloc_new(3);
    args.append_list(lines);
    args.append_bytes(b"v");
    args.append_bytes(&[reg]);
    // SAFETY: both names are literals, and the call takes the list over.
    unsafe {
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
    term: &TermData,
) {
    let mut selection = term.selection.borrow_mut();
    if initial {
        selection.clear();
    }
    selection.extend_from_slice(data);
    if last {
        post(MainWork::SetClipboard(mask, selection.clone()));
    }
}
/// Sets `b:term_title`. Its watchers may run.
pub(super) fn reovim_terminal_buf_set_term_title(mut buffer: LiveBufferMut<'_>, title: &[u8]) {
    let name = c"term_title".to_bytes();
    let key = ApiString {
        data: name.as_ptr().cast_mut(),
        size: name.len(),
    };
    let mut err = crate::decoration::ApiError {
        kind: -1,
        message: ptr::null_mut(),
    };
    buffer.write(buf::LOCKED, buffer.read(buf::LOCKED) + 1);
    // SAFETY: the buffer is locked, so its variables live as long as this block.
    if let Some(mut variables) = unsafe { Variables::from_raw(buffer.read(buf::VARS).cast()) } {
        variables.set(&key, obj_string(title), false, None, &mut err);
    }
    buffer.write(buf::LOCKED, buffer.read(buf::LOCKED) - 1);
    clear_error_ref(&mut err);
    status_redraw_buf(buffer.raw());
}
fn set_title(term: &TermData, title: &[u8]) {
    if let Some(buffer) = BufferNumber::from(term.buf_handle.get()).get_mut() {
        reovim_terminal_buf_set_term_title(buffer, title);
    }
}
pub(super) fn reovim_term_settermprop(
    prop: i32,
    value: i32,
    data: &[u8],
    first: bool,
    last: bool,
    term: &TermData,
) -> i32 {
    let on = value != 0;
    let invalidate = || refresh::reovim_terminal_invalidate_terminal(term, -1, -1);
    match prop {
        1 => {
            term.update_cursor(|cursor| cursor.visible = on);
            invalidate();
        }
        2 => {
            term.update_cursor(|cursor| cursor.blink = on);
            term.pending_cursor.set(true);
            invalidate();
        }
        3 => term.in_altscreen.set(on),
        4 => {
            if first && last {
                set_title(term, data);
                return 1;
            }
            {
                let mut title = term.title.borrow_mut();
                if first {
                    title.clear();
                }
                title.extend_from_slice(data);
            }
            if last {
                set_title(term, &term.title.take());
            }
        }
        7 => {
            term.update_cursor(|cursor| cursor.shape = value);
            term.pending_cursor.set(true);
            invalidate();
        }
        8 => term.forward_mouse.set(on),
        10 => term.theme_updates.set(on),
        11 => {
            term.synchronized_output.set(on);
            if !on {
                term.sync_flush_pending.set(true);
            }
        }
        _ => return 0,
    }
    1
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
