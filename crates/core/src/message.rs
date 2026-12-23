//! Message history and scrollback borrow Native state and allocator ownership.
pub mod retired;
use crate::script::api_object::ApiString;
use core::{ffi::c_void, ptr};
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Chunk {
    pub text: ApiString,
    pub highlight: i32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Highlighted {
    pub size: usize,
    pub capacity: usize,
    pub items: *mut Chunk,
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct HistoryChunk {
    /// NUL-terminated byte payload for display/API handoff.
    text: Vec<u8>,
    highlight: i32,
}

impl HistoryChunk {
    fn from_bytes(bytes: &[u8], highlight: i32) -> Self {
        let mut text = Vec::with_capacity(bytes.len() + 1);
        text.extend_from_slice(bytes);
        text.push(0);
        Self { text, highlight }
    }

    #[inline]
    fn bytes(&self) -> &[u8] {
        &self.text[..self.text.len().saturating_sub(1)]
    }

    #[inline]
    fn cstr_bytes(&self) -> &[u8] {
        self.text.split(|&b| b == 0).next().unwrap_or(&[])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HistoryEntry {
    chunks: Vec<HistoryChunk>,
    /// Optional NUL-terminated message kind (e.g. `b"echomsg\0"`).
    kind: Option<Vec<u8>>,
    temporary: bool,
    append: bool,
}

impl HistoryEntry {
    #[inline]
    fn kind_bytes(&self) -> Option<&[u8]> {
        self.kind
            .as_deref()
            .map(|v| &v[..v.len().saturating_sub(1)])
    }
}

/// Safe Rust message history replacing the C-ported intrusive doubly-linked
/// `MessageHistoryEntry` list, `Highlighted` kvec allocations, and 6 `MSG_HIST_*` globals.
#[derive(Debug)]
struct MessageHistory {
    entries: std::collections::VecDeque<HistoryEntry>,
    /// Index of the first entry added since the last `clear_temporary()`, or `entries.len()`.
    temp_start: usize,
    /// Number of non-temporary entries currently stored.
    non_temp_len: i32,
    /// Maximum number of non-temporary entries retained (`messagesopt` `history:N`, default 500).
    maximum: i32,
    /// Whether the next push should flush temporary entries first.
    do_clear_temp: bool,
}

impl Default for MessageHistory {
    fn default() -> Self {
        Self {
            entries: std::collections::VecDeque::new(),
            temp_start: 0,
            non_temp_len: 0,
            maximum: 500,
            do_clear_temp: true,
        }
    }
}

impl MessageHistory {
    fn mark_clear_temporary(&mut self) {
        self.do_clear_temp = true;
    }

    fn clear_temporary(&mut self) {
        if self.temp_start < self.entries.len() {
            let start = self.temp_start;
            let mut idx = 0usize;
            self.entries.retain(|entry| {
                let keep = idx < start || !entry.temporary;
                idx += 1;
                keep
            });
        }
        self.temp_start = self.entries.len();
    }

    fn clear(&mut self, keep: i32) {
        while self.non_temp_len > keep || (keep == 0 && !self.entries.is_empty()) {
            let Some(front) = self.entries.pop_front() else {
                break;
            };
            if !front.temporary {
                self.non_temp_len -= 1;
            }
            self.temp_start = self.temp_start.saturating_sub(1);
        }
    }

    fn set_maximum(&mut self, maximum: i32) {
        self.maximum = maximum;
        self.clear(maximum);
    }

    fn take_pending_clear_temp(&mut self) {
        if self.do_clear_temp {
            self.clear_temporary();
            self.do_clear_temp = false;
        }
    }

    fn push(
        &mut self,
        chunks: Vec<HistoryChunk>,
        kind: Option<&[u8]>,
        append: bool,
        temporary: bool,
    ) {
        let kind_owned = kind.map(|k| {
            let mut v = Vec::with_capacity(k.len() + 1);
            v.extend_from_slice(k);
            v.push(0);
            v
        });
        self.entries.push_back(HistoryEntry {
            chunks,
            kind: kind_owned,
            temporary,
            append,
        });
        if !temporary {
            self.non_temp_len += 1;
        }
        self.clear(self.maximum);
    }

    fn last_first_chunk_equals(&self, text: &[u8]) -> Option<bool> {
        let last = self.entries.back()?;
        let first = last.chunks.first()?;
        Some(first.cstr_bytes() == text)
    }

    fn snapshot_for_command(
        &self,
        only_recent: bool,
        address_count: i32,
        lastline: i32,
    ) -> Vec<HistoryEntry> {
        let start = if only_recent { self.temp_start } else { 0 };
        let mut skip = if address_count != 0 {
            self.non_temp_len - lastline
        } else {
            0
        };
        let mut out = Vec::new();
        for entry in self.entries.iter().skip(start) {
            if entry.temporary && !only_recent {
                continue;
            }
            let before = skip;
            skip -= 1;
            if before > 0 {
                continue;
            }
            out.push(entry.clone());
        }
        out
    }
}

thread_local! {
    static HISTORY: core::cell::RefCell<MessageHistory> =
        core::cell::RefCell::new(MessageHistory::default());
    static EXT_CHUNKS: core::cell::RefCell<ExtChunkBuffer> =
        core::cell::RefCell::new(ExtChunkBuffer::default());
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ExtChunk {
    attr: i32,
    /// NUL-terminated once sealed in `finish_current`; raw bytes while pending.
    text: Vec<u8>,
    highlight: i32,
}

/// Safe Rust external-UI message chunk accumulator replacing `MSG_EXT_CHUNKS` (`*mut ApiArray`),
/// `MSG_EXT_LAST_CHUNK` (`GArray`), `MSG_EXT_LAST_ATTR`, and `MSG_EXT_LAST_HL_ID`.
#[derive(Debug, Default)]
struct ExtChunkBuffer {
    chunks: Vec<ExtChunk>,
    pending: Option<ExtChunk>,
}

impl ExtChunkBuffer {
    fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    fn append(&mut self, attr: i32, highlight: i32, bytes: &[u8]) {
        if self.pending.as_ref().is_none_or(|p| p.attr != attr) {
            self.finish_current();
            self.pending = Some(ExtChunk {
                attr,
                text: Vec::with_capacity(bytes.len().max(40)),
                highlight,
            });
        }
        if let Some(pending) = self.pending.as_mut() {
            pending.text.extend_from_slice(bytes);
        }
    }

    fn finish_current(&mut self) {
        if let Some(mut pending) = self.pending.take() {
            pending.text.push(0);
            self.chunks.push(pending);
        }
    }

    fn take_chunks(&mut self) -> Vec<ExtChunk> {
        core::mem::take(&mut self.chunks)
    }
}

fn with_ext_chunks_api_array<R>(
    chunks: &[ExtChunk],
    f: impl FnOnce(crate::script::api_object::ApiArray) -> R,
) -> R {
    use crate::script::api_object::{ApiArray, ApiData, ApiObject};
    let mut tuples: Vec<[ApiObject; 3]> = chunks
        .iter()
        .map(|chunk| {
            let text_len = chunk.text.len().saturating_sub(1);
            let text = ApiString {
                data: if text_len == 0 {
                    ptr::null_mut()
                } else {
                    chunk.text.as_ptr().cast_mut()
                },
                size: text_len,
            };
            [
                integer(i64::from(chunk.attr)),
                ApiObject {
                    kind: 4,
                    data: ApiData { string: text },
                },
                integer(i64::from(chunk.highlight)),
            ]
        })
        .collect();
    let mut items: Vec<ApiObject> = tuples
        .iter_mut()
        .map(|tuple| ApiObject {
            kind: 5,
            data: ApiData {
                array: ApiArray {
                    size: 3,
                    capacity: 3,
                    items: tuple.as_mut_ptr(),
                },
            },
        })
        .collect();
    let array = ApiArray {
        size: items.len(),
        capacity: items.capacity(),
        items: if items.is_empty() {
            ptr::null_mut()
        } else {
            items.as_mut_ptr()
        },
    };
    f(array)
}
#[derive(Debug, Clone, PartialEq, Eq)]
struct ScrollChunk {
    eol: bool,
    column: i32,
    highlight: i32,
    /// NUL-terminated byte payload for display handoff.
    text: Vec<u8>,
}

impl ScrollChunk {
    #[inline]
    fn bytes(&self) -> &[u8] {
        &self.text[..self.text.len().saturating_sub(1)]
    }
}

/// Safe Rust scrollback buffer replacing the C-ported intrusive doubly-linked
/// `msgchunk_T` list and flexible-array manual `malloc`/`free` management.
#[derive(Debug, Default)]
struct Scrollback {
    chunks: Vec<ScrollChunk>,
    clear_mode: i32,
}

impl Scrollback {
    fn line_start(&self, mut idx: usize) -> usize {
        while idx > 0 && !self.chunks[idx - 1].eol {
            idx -= 1;
        }
        idx
    }

    fn last_line_start(&self) -> Option<usize> {
        self.chunks.len().checked_sub(1).map(|i| self.line_start(i))
    }

    fn prev_line_start(&self, line_idx: usize) -> Option<usize> {
        line_idx.checked_sub(1).map(|i| self.line_start(i))
    }

    fn end_line(&mut self) {
        if let Some(last) = self.chunks.last_mut() {
            last.eol = true;
        }
    }

    fn clear(&mut self, all: bool) {
        if all {
            self.chunks.clear();
        } else if let Some(start) = self.last_line_start() {
            self.chunks.drain(..start);
        }
    }

    fn restart_cmdline(&mut self) {
        self.clear_mode = 2;
        if self.chunks.last().is_some_and(|c| !c.eol) {
            let start = self.line_start(self.chunks.len() - 1);
            self.chunks.truncate(start);
        }
    }

    fn start_cmdline(&mut self) {
        if self.clear_mode == 2 {
            self.restart_cmdline();
        } else {
            self.end_line();
            self.clear_mode = 2;
        }
    }

    fn set_clear_mode(&mut self, mode: i32) {
        self.clear_mode = mode;
    }

    fn store_bytes(&mut self, mut bytes: &[u8], highlight: i32, column: i32, finish: bool) {
        if self.clear_mode == 1 || self.clear_mode == 3 {
            let mode = self.clear_mode;
            self.clear(mode == 1);
            self.end_line();
            let skip = scroll_advance_leading_newline(mode, bytes);
            bytes = &bytes[skip..];
            self.clear_mode = 0;
        }
        if !bytes.is_empty() {
            let mut text = Vec::with_capacity(bytes.len() + 1);
            text.extend_from_slice(bytes);
            text.push(0);
            self.chunks.push(ScrollChunk {
                eol: finish,
                column,
                highlight,
                text,
            });
        } else if finish {
            self.end_line();
        }
    }

    /// Snapshot all chunks belonging to the line starting at `start_idx`, along
    /// with the starting index of the following line (if any).
    fn snapshot_line(&self, start_idx: usize) -> (Vec<ScrollChunk>, Option<usize>) {
        if start_idx >= self.chunks.len() {
            return (Vec::new(), None);
        }
        let mut out = Vec::new();
        let mut idx = start_idx;
        loop {
            let chunk = &self.chunks[idx];
            out.push(chunk.clone());
            let next = idx + 1;
            if chunk.eol || next >= self.chunks.len() {
                return (out, (next < self.chunks.len()).then_some(next));
            }
            idx = next;
        }
    }
}

thread_local! {
    static SCROLLBACK: core::cell::RefCell<Scrollback> =
        core::cell::RefCell::new(Scrollback::default());
    static SOURCE_TRACKER: core::cell::RefCell<SourceTracker> =
        core::cell::RefCell::new(SourceTracker::default());
    static CONFIRM: core::cell::RefCell<ConfirmState> =
        core::cell::RefCell::new(ConfirmState::default());
}

/// Safe Rust error-source location tracker replacing `LAST_SOURCING_NAME` (`xstrdup`/`free`)
/// and `LAST_SOURCING_LNUM`.
#[derive(Debug, Default)]
struct SourceTracker {
    last_name: Option<Vec<u8>>,
    last_line: i32,
}

impl SourceTracker {
    fn reset(&mut self) {
        self.last_name = None;
        self.last_line = 0;
    }

    fn is_different_name(&self, name: &[u8]) -> bool {
        self.last_name.as_deref() != Some(name)
    }

    fn needs_line(&self, name: &[u8], line: i32) -> bool {
        line != 0 && (self.is_different_name(name) || line != self.last_line)
    }

    fn set_line(&mut self, line: i32) {
        self.last_line = line;
    }

    fn set_name(&mut self, name: Option<&[u8]>) {
        self.last_name = name.map(|n| n.to_vec());
    }
}

/// Safe Rust confirm-dialog state replacing `CONFIRM_MSG`, `CONFIRM_BUTTONS` (`malloc`/`free`),
/// and `CONFIRM_MSG_USED`.
#[derive(Debug, Default)]
struct ConfirmState {
    /// Optional NUL-terminated dialog prompt text.
    text: Option<Vec<u8>>,
    /// NUL-terminated formatted buttons prompt (e.g. `"[Y]es, (N)o: \0"`).
    buttons: Vec<u8>,
    /// Nesting depth while displaying the confirm message.
    used: i32,
}

impl ConfirmState {
    fn has_text(&self) -> bool {
        self.text.is_some()
    }

    fn is_used(&self) -> bool {
        self.used != 0
    }

    fn set_dialog(&mut self, text_bytes: &[u8], ext_messages: bool, buttons: Vec<u8>) {
        let mut text = vec![0u8; text_bytes.len() + 3];
        let len = format_confirm_text(text_bytes, ext_messages, &mut text);
        text.truncate(len + 1);
        self.text = Some(text);
        self.buttons = buttons;
    }

    fn clear_text(&mut self) {
        self.text = None;
    }

    fn buttons_or_empty(&self) -> Vec<u8> {
        if self.buttons.is_empty() {
            vec![0]
        } else {
            self.buttons.clone()
        }
    }
}
#[repr(C)]
pub struct SourceFrame {
    pub line: i32,
    pub name: *mut u8,
    pub kind: i32,
    pub info: *mut c_void,
}
#[repr(C)]
pub struct MessageData {
    pub source: ApiString,
    pub percent: i64,
    pub title: ApiString,
    pub status: ApiString,
    pub data: crate::script::api_object::ApiDict,
}
unsafe fn free_highlighted(message: Highlighted) {
    // SAFETY: Caller passes a C-owned `Highlighted` whose chunk buffers and `items` array are heap-allocated.
    unsafe {
        for &chunk in highlighted_chunks(&message) {
            reovim_base::allocation::ops::free(chunk.text.data.cast());
        }
        reovim_base::allocation::ops::free(message.items.cast());
    }
}
fn clear_history(keep: i32) {
    HISTORY.with(|h| h.borrow_mut().clear(keep));
}
fn clear_temporary() {
    HISTORY.with(|h| h.borrow_mut().clear_temporary());
}
fn push_history_chunks(chunks: Vec<HistoryChunk>, temporary: bool) {
    HISTORY.with(|h| h.borrow_mut().take_pending_clear_temp());
    if reovim_base::editor_globals::msg_hist_off() || reovim_base::editor_globals::msg_silent() != 0
    {
        return;
    }
    let append = host::append().load(core::sync::atomic::Ordering::Relaxed);
    host::with_atomic_cstr(host::kind(), |kind| {
        HISTORY.with(|h| {
            h.borrow_mut().push(
                chunks,
                kind.map(core::ffi::CStr::to_bytes),
                append,
                temporary,
            )
        });
    });
    host::history_added().store(true, core::sync::atomic::Ordering::Relaxed);
}
unsafe fn copy_highlighted_chunks(message: Highlighted) -> Vec<HistoryChunk> {
    // SAFETY: Caller passes a valid `Highlighted` with `message.size` initialized `Chunk`s.
    unsafe {
        let slice = highlighted_chunks(&message);
        let mut chunks = Vec::with_capacity(slice.len());
        for &chunk in slice {
            let bytes = if chunk.text.data.is_null() || chunk.text.size == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(chunk.text.data, chunk.text.size)
            };
            chunks.push(HistoryChunk::from_bytes(bytes, chunk.highlight));
        }
        chunks
    }
}
#[inline]
fn trim_history_newlines(mut bytes: &[u8]) -> &[u8] {
    while let Some(rest) = bytes.strip_prefix(b"\n") {
        bytes = rest;
    }
    while let Some(rest) = bytes.strip_suffix(b"\n") {
        bytes = rest;
    }
    bytes
}

#[inline]
fn scroll_advance_leading_newline(scroll_clear: i32, bytes: &[u8]) -> usize {
    usize::from(scroll_clear == 3 && bytes.first() == Some(&b'\n'))
}

fn add_history_bytes(bytes: &[u8], highlight: i32) {
    let trimmed = trim_history_newlines(bytes);
    if trimmed.is_empty() {
        return;
    }
    push_history_chunks(vec![HistoryChunk::from_bytes(trimmed, highlight)], false);
}

/// Views a C string pointer with an optional byte limit (`< 0` = NUL-terminated) as a byte slice.
///
/// # Safety
/// If `maximum < 0`, `text` must point to a valid NUL-terminated C string.
/// If `maximum >= 0`, `text` must be readable for `maximum` bytes or up to an earlier NUL.
unsafe fn cstr_bounded_bytes<'a>(text: *const u8, maximum: isize) -> &'a [u8] {
    if text.is_null() {
        return &[];
    }
    // SAFETY: Caller guarantees `text` is NUL-terminated or readable through `maximum` bytes.
    unsafe {
        if maximum < 0 {
            core::ffi::CStr::from_ptr(text.cast()).to_bytes()
        } else {
            let max = maximum as usize;
            let mut len = 0usize;
            while len < max && *text.add(len) != 0 {
                len += 1;
            }
            core::slice::from_raw_parts(text, len)
        }
    }
}
fn end_line() {
    SCROLLBACK.with(|sb| sb.borrow_mut().end_line());
}
fn clear_scroll(all: bool) {
    SCROLLBACK.with(|sb| sb.borrow_mut().clear(all));
}
fn restart_scroll() {
    SCROLLBACK.with(|sb| sb.borrow_mut().restart_cmdline());
}
fn start_scroll() {
    SCROLLBACK.with(|sb| sb.borrow_mut().start_cmdline());
}
macro_rules! export {
    (safe $name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
        /// # Safety
        /// Native message storage and allocator lifetimes obey the original message contract.
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret $body
    };
    ($name:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block) => {
        /// # Safety
        /// Native message storage and allocator lifetimes obey the original message contract.
        pub unsafe extern "C-unwind" fn $name($($arg:$ty),*) -> $ret {
            // SAFETY: Caller upholds the C-unwind ABI and message subsystem invariants.
            unsafe { $body }
        }
    };
}
export!(reovim_hl_msg_free,(message:Highlighted)->(), {free_highlighted(message)});
export!(reovim_msg_hist_add,(text:*const u8,len:i32,highlight:i32)->(), {
    let bytes = if text.is_null() || len == 0 {
        &[]
    } else {
        let size = if len < 0 {
            crate::garray::string_len(text)
        } else {
            len as usize
        };
        core::slice::from_raw_parts(text, size)
    };
    add_history_bytes(bytes, highlight);
});
/// # Safety
/// Editor main-thread ABI entry point for trimming message history to `keep` entries.
pub unsafe extern "C-unwind" fn reovim_msg_hist_clear(keep: i32) {
    clear_history(keep);
}
/// # Safety
/// Editor main-thread ABI entry point for clearing temporary message history entries.
pub unsafe extern "C-unwind" fn reovim_msg_hist_clear_temp() {
    clear_temporary();
}
export!(reovim_store_sb_text,(start:*mut *const u8,end:*const u8,highlight:i32,column:*mut i32,finish:i32)->(), {
    let bytes = if end > *start {
        core::slice::from_raw_parts(*start, end.offset_from(*start) as usize)
    } else {
        &[]
    };
    let col = *column;
    SCROLLBACK.with(|sb| {
        sb.borrow_mut().store_bytes(bytes, highlight, col, finish != 0);
    });
    *start = end;
    *column = 0;
});
export!(safe reovim_may_clear_sb_text,()->(), {flush_external();SCROLLBACK.with(|sb| sb.borrow_mut().set_clear_mode(1));HISTORY.with(|h| h.borrow_mut().mark_clear_temporary());});
/// # Safety
/// Editor main-thread ABI entry point for starting command-line scrollback capture.
pub unsafe extern "C-unwind" fn reovim_sb_text_start_cmdline() {
    start_scroll();
}
/// # Safety
/// Editor main-thread ABI entry point for restarting command-line scrollback capture.
pub unsafe extern "C-unwind" fn reovim_sb_text_restart_cmdline() {
    restart_scroll();
}
/// # Safety
/// Editor main-thread ABI entry point for ending command-line scrollback capture.
pub unsafe extern "C-unwind" fn reovim_sb_text_end_cmdline() {
    SCROLLBACK.with(|sb| sb.borrow_mut().set_clear_mode(3));
}
/// # Safety
/// Editor main-thread ABI entry point for clearing scrollback text.
pub unsafe extern "C-unwind" fn reovim_clear_sb_text(all: bool) {
    clear_scroll(all);
}
/// # Safety
/// Editor main-thread ABI entry point for marking scrollback end-of-line.
pub unsafe extern "C-unwind" fn reovim_msg_sb_eol() {
    end_line();
}

/// Decodes a leading `K_SPECIAL` / `KS_MODIFIER` sequence from a NUL-free byte slice.
/// Returns `(code, modifiers, offset, is_special)` where `offset` is the byte offset of
/// the final consumed byte before the trailing advance in `special_text`.
fn decode_special_prefix(bytes: &[u8]) -> (i32, i32, usize, bool) {
    let mut offset = 0usize;
    let mut code = bytes.first().copied().map_or(0, i32::from);
    let mut modifiers = 0i32;
    let mut special = false;
    if code == 128 && bytes.len() >= 3 {
        if bytes[1] == 252 {
            modifiers = i32::from(bytes[2]);
            offset = 3;
            code = bytes.get(offset).copied().map_or(0, i32::from);
        }
        if code == 128 && offset + 2 < bytes.len() {
            let a = i32::from(bytes[offset + 1]);
            let b = i32::from(bytes[offset + 2]);
            code = if a == 254 {
                128
            } else if a == 255 {
                -(255 + (88 << 8))
            } else {
                -(a + (b << 8))
            };
            offset += 2;
        }
        special = code < 0 || modifiers != 0;
    }
    (code, modifiers, offset, special)
}

/// Static NUL-terminated 1-byte C strings for every byte value `0..=255`.
/// Replaces the former mutable global `MESSAGE_SPECIAL_BUFFER` in `special_text`.
const SINGLE_BYTE_CSTRS: [[u8; 2]; 256] = {
    let mut table = [[0u8; 2]; 256];
    let mut i = 0usize;
    while i < 256 {
        table[i] = [i as u8, 0];
        i += 1;
    }
    table
};

#[inline]
const fn single_byte_cstr(byte: u8) -> &'static [u8; 2] {
    &SINGLE_BYTE_CSTRS[byte as usize]
}

#[inline]
fn needs_special_key_name(code: i32, special: bool, spaces: bool, less: bool) -> bool {
    special || code < 32 || (spaces && code == 32) || (less && code == 60)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpecialPart {
    Unescaped {
        buf: [u8; 6],
        len: usize,
    },
    KeyName {
        code: i32,
        modifiers: i32,
        buf: [u8; 33],
        len: usize,
    },
    Single(u8),
}

impl SpecialPart {
    #[inline]
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Unescaped { buf, len } => &buf[..*len],
            Self::KeyName { buf, len, .. } => &buf[..*len],
            Self::Single(b) => &single_byte_cstr(*b)[..1],
        }
    }
}

fn special_text_slice_with(
    bytes: &[u8],
    spaces: bool,
    less: bool,
    is_print: impl Fn(i32) -> bool,
    write_transchar: impl FnOnce(i32, &mut [u8]) -> usize,
) -> (usize, SpecialPart) {
    if let Some((consumed, buf, used)) = crate::text_unicode::mb_unescape_slice(bytes, 128, 254, 88)
    {
        return (consumed, SpecialPart::Unescaped { buf, len: used });
    }
    let prefix = &bytes[..bytes.len().min(6)];
    let (mut code, modifiers, mut offset, special) = decode_special_prefix(prefix);
    if code >= 0 && crate::utf8::lead_length(code as u8) > 1 {
        if let Some((consumed, buf, used)) =
            crate::text_unicode::mb_unescape_slice(&bytes[offset..], 128, 254, 88)
        {
            offset += consumed;
            code = crate::utf8::decode_with_length_slice(&buf[..used]).1;
        } else {
            offset += usize::from(offset < bytes.len());
        }
    } else {
        offset += usize::from(offset < bytes.len());
    }
    if needs_special_key_name(code, special, spaces, less) {
        let mut buf = [0u8; 33];
        let len = crate::keycodes::format_special_key_name(
            code,
            modifiers,
            &mut buf,
            is_print,
            write_transchar,
        );
        return (
            offset,
            SpecialPart::KeyName {
                code,
                modifiers,
                buf,
                len,
            },
        );
    }
    (offset, SpecialPart::Single(code as u8))
}

fn special_text_slice(bytes: &[u8], spaces: bool, less: bool) -> (usize, SpecialPart) {
    special_text_slice_with(bytes, spaces, less, host::isprint, |ch, dst| {
        let mut tmp = [0u8; 16];
        let n = translated_copy(ch, false, &mut tmp);
        let copy_len = n.min(dst.len());
        dst[..copy_len].copy_from_slice(&tmp[..copy_len]);
        copy_len
    })
}

fn special_save_bytes(bytes: &[u8], spaces: bool, less: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(40);
    let mut pos = 0usize;
    while pos < bytes.len() {
        let (consumed, part) = special_text_slice(&bytes[pos..], spaces, less);
        out.extend_from_slice(part.as_bytes());
        pos += consumed.max(1);
    }
    out
}
#[inline(always)]
fn is_plain_special_ascii(b: u8, spaces: bool, less: bool) -> bool {
    (32..128).contains(&b) && !(spaces && b == b' ') && !(less && b == b'<')
}

#[inline]
fn is_plain_special_ascii_slice(bytes: &[u8], spaces: bool, less: bool) -> bool {
    bytes
        .iter()
        .all(|&b| is_plain_special_ascii(b, spaces, less))
}

/// Single-pass stack-first accumulator for `str2special_arena` (spills to `Vec<u8>` past 256 bytes).
struct SpecialAccum {
    stack: [u8; 256],
    stack_len: usize,
    heap: Option<Vec<u8>>,
}

impl SpecialAccum {
    #[inline]
    fn new() -> Self {
        Self {
            stack: [0; 256],
            stack_len: 0,
            heap: None,
        }
    }

    #[inline]
    fn push_byte(&mut self, b: u8) {
        if let Some(vec) = &mut self.heap {
            vec.push(b);
        } else if self.stack_len < self.stack.len() {
            self.stack[self.stack_len] = b;
            self.stack_len += 1;
        } else {
            let mut vec = Vec::with_capacity(self.stack_len + 64);
            vec.extend_from_slice(&self.stack[..self.stack_len]);
            vec.push(b);
            self.heap = Some(vec);
        }
    }

    #[inline]
    fn push_slice(&mut self, bytes: &[u8]) {
        if let Some(vec) = &mut self.heap {
            vec.extend_from_slice(bytes);
        } else if self.stack_len + bytes.len() <= self.stack.len() {
            self.stack[self.stack_len..self.stack_len + bytes.len()].copy_from_slice(bytes);
            self.stack_len += bytes.len();
        } else {
            let mut vec = Vec::with_capacity((self.stack_len + bytes.len()).max(320));
            vec.extend_from_slice(&self.stack[..self.stack_len]);
            vec.extend_from_slice(bytes);
            self.heap = Some(vec);
        }
    }

    #[inline]
    fn as_slice(&self) -> &[u8] {
        match &self.heap {
            Some(vec) => vec.as_slice(),
            None => &self.stack[..self.stack_len],
        }
    }
}

fn special_arena_bytes(bytes: &[u8], spaces: bool, less: bool) -> SpecialAccum {
    let mut accum = SpecialAccum::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let b = bytes[pos];
        if is_plain_special_ascii(b, spaces, less) {
            accum.push_byte(b);
            pos += 1;
        } else {
            let (consumed, part) = special_text_slice(&bytes[pos..], spaces, less);
            accum.push_slice(part.as_bytes());
            pos += consumed.max(1);
        }
    }
    accum
}
/// Pure Safe Rust bounded writer for special-key text into `out`.
/// Always NUL-terminates when `out` is non-empty; returns bytes written excluding NUL.
fn special_buffer_into_with(
    bytes: &[u8],
    out: &mut [u8],
    is_print: impl Fn(i32) -> bool,
    mut write_transchar: impl FnMut(i32, &mut [u8]) -> usize,
) -> usize {
    if out.is_empty() {
        return 0;
    }
    let mut pos = 0usize;
    let mut written = 0usize;
    while pos < bytes.len() {
        let (consumed, part) =
            special_text_slice_with(&bytes[pos..], false, false, &is_print, &mut write_transchar);
        let part_bytes = part.as_bytes();
        if out.len() - written <= part_bytes.len() {
            break;
        }
        out[written..written + part_bytes.len()].copy_from_slice(part_bytes);
        written += part_bytes.len();
        pos += consumed.max(1);
    }
    out[written] = 0;
    written
}

fn special_buffer_into(bytes: &[u8], out: &mut [u8]) {
    let _ = special_buffer_into_with(bytes, out, host::isprint, |ch, dst| {
        let mut tmp = [0u8; 16];
        let n = translated_copy(ch, false, &mut tmp);
        let copy_len = n.min(dst.len());
        dst[..copy_len].copy_from_slice(&tmp[..copy_len]);
        copy_len
    });
}
export!(reovim_str2special,(cursor:*mut *const u8,spaces:bool,less:bool)->*const u8, {
    let p = *cursor;
    let bytes = cstr_bounded_bytes(p, 24);
    let (consumed, part) = special_text_slice(bytes, spaces, less);
    *cursor = p.add(consumed);
    match part {
        SpecialPart::Unescaped { buf, len } => {
            let dst = core::slice::from_raw_parts_mut(host::unescape_buffer(), len + 1);
            dst.copy_from_slice(&buf[..=len]);
            host::unescape_buffer()
        }
        SpecialPart::KeyName { code, modifiers, .. } => {
            crate::keycodes::reovim_get_special_key_name(code, modifiers)
        }
        SpecialPart::Single(b) => single_byte_cstr(b).as_ptr(),
    }
});
export!(reovim_str2special_save,(text:*const u8,spaces:bool,less:bool)->*mut u8, {
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    let out = special_save_bytes(bytes, spaces, less);
    alloc_c_cstr(&out)
});
export!(reovim_str2special_arena,(text:*const u8,spaces:bool,less:bool,arena:*mut crate::allocation::Arena)->*mut u8, {
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    if is_plain_special_ascii_slice(bytes, spaces, less) {
        return crate::allocation::reovim_arena_memdupz(arena, bytes.as_ptr(), bytes.len());
    }
    let accum = special_arena_bytes(bytes, spaces, less);
    let out = accum.as_slice();
    crate::allocation::reovim_arena_memdupz(arena, out.as_ptr(), out.len())
});
export!(reovim_str2specialbuf,(text:*const u8,output:*mut u8,length:usize)->(), {
    if length == 0 {
        return;
    }
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    let out = core::slice::from_raw_parts_mut(output, length);
    special_buffer_into(bytes, out);
});

fn set_kind(kind: *const u8) {
    flush_external();
    host::kind().store(kind.cast_mut(), core::sync::atomic::Ordering::Relaxed);
    if !host::append().load(core::sync::atomic::Ordering::Relaxed) {
        host::redirection_column().store(0, core::sync::atomic::Ordering::Relaxed);
    }
}

fn verbose_enter() {
    if host::has_verbose_file() {
        reovim_base::editor_globals::add_msg_silent(1);
    }
    if !reovim_base::editor_globals::msg_ext_skip_verbose() {
        let current_kind = host::kind().load(core::sync::atomic::Ordering::Relaxed);
        if current_kind.cast_const() != host::verbose_kind() {
            host::previous_verbose_kind()
                .store(current_kind, core::sync::atomic::Ordering::Relaxed);
        }
        set_kind(host::verbose_kind());
    }
    reovim_base::editor_globals::set_msg_ext_skip_verbose(false);
}
fn verbose_leave() {
    if host::has_verbose_file() {
        reovim_base::editor_globals::add_msg_silent(-(1));
        if reovim_base::editor_globals::msg_silent() < 0 {
            reovim_base::editor_globals::set_msg_silent(0);
        }
    }
    let prev_kind = host::previous_verbose_kind().load(core::sync::atomic::Ordering::Relaxed);
    if !prev_kind.is_null() {
        set_kind(prev_kind.cast_const());
        host::previous_verbose_kind().store(ptr::null_mut(), core::sync::atomic::Ordering::Relaxed);
    }
}
export!(safe reovim_msg_ext_set_kind,(kind:*const u8)->(), {set_kind(kind)});
export!(safe reovim_msg_ext_set_append,(append:bool)->(), {flush_external();host::append().store(append, core::sync::atomic::Ordering::Relaxed);});
export!(safe reovim_msg_ext_set_trigger,(trigger:*const u8)->(), {flush_external();host::trigger().store(trigger.cast_mut(), core::sync::atomic::Ordering::Relaxed);});
export!(safe reovim_verbose_enter,()->(), {verbose_enter()});
export!(safe reovim_verbose_leave,()->(), {verbose_leave()});
export!(safe reovim_verbose_enter_scroll,()->(), {verbose_enter();if !host::has_verbose_file() {reovim_base::editor_globals::set_msg_scroll(1);}});
export!(safe reovim_verbose_leave_scroll,()->(), {verbose_leave();if !host::has_verbose_file() {reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());}});

fn puts_bytes(bytes: &[u8], highlight: i32, history: bool) {
    deliver_bytes(bytes, highlight, history, bytes.is_empty());
}

fn cluster_slice(bytes: &[u8], bounded: bool) -> i32 {
    let arabic = host::arabic_bidi_active();
    let mut cb = |a: i32, b: i32, state: &mut i32| -> bool {
        crate::utf8proc::grapheme_break_stateful(a, b, Some(state))
    };
    let len = if bounded {
        crate::grapheme::cluster_len_slice::<true>(bytes, arabic, &mut cb)
    } else {
        crate::grapheme::cluster_len_slice::<false>(bytes, arabic, &mut cb)
    };
    len as i32
}

/// `ff` is the format that decides how CR shows: curbuf's for C `transchar(c)`, `Unix` (`^M`) for
/// message output, which C translates with a NULL buffer.
pub unsafe fn translated(code: i32, byte: bool, ff: reovim_base::text::FileFormat) -> *mut u8 {
    let uhex = host::display_uhex();
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let buf = crate::upcalls_l4_eval::reovim_upcall_l4e_t_transchar_buf();
        if byte && code >= 128 {
            crate::text::reovim_text_nonprint(buf, code, ff, uhex);
            buf
        } else {
            crate::text::reovim_text_translate(
                code,
                buf,
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab(),
                crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab_init(),
                ff,
                uhex,
            )
        }
    }
}

fn translated_copy(code: i32, byte: bool, out: &mut [u8; 16]) -> usize {
    // SAFETY: `translated` returns a NUL-terminated buffer of at most 11 bytes on the main thread.
    let len = unsafe {
        let ptr = translated(code, byte, reovim_base::text::FileFormat::Unix);
        let bytes = core::ffi::CStr::from_ptr(ptr.cast()).to_bytes();
        let len = bytes.len().min(out.len() - 1);
        out[..len].copy_from_slice(&bytes[..len]);
        len
    };
    out[len] = 0;
    len
}

fn unicode_cells_slice(bytes: &[u8]) -> i32 {
    if bytes.first().copied().unwrap_or(0) < 128 {
        return 1;
    }
    let mut tmp = [0u8; 16];
    let n = bytes.len().min(tmp.len() - 1);
    tmp[..n].copy_from_slice(&bytes[..n]);
    // SAFETY: `tmp` is stack-allocated and NUL-terminated at `tmp[n]`; width tables are main-thread static.
    unsafe {
        let widths = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_unicode_ptr2cells(
            tmp.as_ptr(),
            &widths,
            crate::options::host::unicode_property(),
        )
    }
}

fn outtrans_bytes(text: &[u8], highlight: i32, history: bool) -> i32 {
    outtrans_part(text, highlight, history, text.is_empty())
}
/// Prints `bytes`, a part of a message text; it may be empty although the text is not.
/// Only an empty text (`empty_text`) is shown to an ext_messages UI as an "empty" message.
fn outtrans_part(bytes: &[u8], highlight: i32, history: bool, empty_text: bool) -> i32 {
    let mut result = 0;
    let mut pos = 0usize;
    let mut plain = 0usize;
    let saved = reovim_base::editor_globals::got_int();
    reovim_base::editor_globals::set_got_int(false);
    if history {
        add_history_bytes(bytes, highlight);
    }
    if reovim_base::editor_globals::msg_silent() == 0
        && !bytes.is_empty()
        && reovim_base::editor_globals::msg_row() >= reovim_base::editor_globals::cmdline_row()
        && reovim_base::editor_globals::msg_col() == 0
    {
        reovim_base::editor_globals::set_clear_cmdline(false);
        reovim_base::editor_globals::set_mode_displayed(false);
    }
    let hl_or_special = if highlight == 0 {
        host::highlights()[0]
    } else {
        highlight
    };
    while pos < bytes.len() && !reovim_base::editor_globals::got_int() {
        let rest = &bytes[pos..];
        let size = cluster_slice(rest, true);
        if size > 1 {
            let (_, code) = crate::utf8::decode_with_length_slice(rest);
            if host::isprint(code) {
                result += unicode_cells_slice(rest);
            } else {
                if pos > plain {
                    deliver_bytes(&bytes[plain..pos], highlight, history, false);
                }
                plain = pos + size as usize;
                let mut trans = [0u8; 16];
                let tlen = translated_copy(code, false, &mut trans);
                puts_bytes(&trans[..tlen], hl_or_special, false);
                result += host::char2cells(code);
            }
            pos += size as usize;
        } else {
            let mut trans = [0u8; 16];
            let tlen = translated_copy(i32::from(bytes[pos]), true, &mut trans);
            if tlen > 1 {
                if pos > plain {
                    deliver_bytes(&bytes[plain..pos], highlight, history, false);
                }
                plain = pos + 1;
                puts_bytes(&trans[..tlen], hl_or_special, false);
                result += tlen as i32;
            } else {
                result += 1;
            }
            pos += 1;
        }
    }
    if (pos > plain || plain == 0) && !reovim_base::editor_globals::got_int() {
        deliver_bytes(&bytes[plain..pos], highlight, history, empty_text);
    }
    reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | saved);
    result
}

fn put_character(code: i32, highlight: i32) {
    let mut buffer = [0u8; 7];
    let n = if code < 0 {
        let key = code.wrapping_neg();
        buffer[0] = 128;
        buffer[1] = key as u8;
        buffer[2] = (key >> 8) as u8;
        3
    } else {
        crate::unicode::char2bytes_slice(code, &mut buffer)
    };
    let len = buffer[..n].iter().position(|&b| b == 0).unwrap_or(n);
    deliver_bytes(&buffer[..len], highlight, false, len == 0);
}
/// Pure Safe Rust decimal `i32` formatter into a 20-byte NUL-terminated buffer.
/// Returns the starting index of the formatted string within `buffer`.
fn format_i32_cstr(number: i32, buffer: &mut [u8; 20]) -> usize {
    buffer[19] = 0;
    let mut index = 19;
    let mut value = number.unsigned_abs();
    loop {
        index -= 1;
        buffer[index] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    if number < 0 {
        index -= 1;
        buffer[index] = b'-';
    }
    index
}

fn out_number(number: i32) {
    let mut buffer = [0u8; 20];
    let index = format_i32_cstr(number, &mut buffer);
    let end = buffer.len() - 1;
    deliver_bytes(&buffer[index..end], 0, false, false);
}
#[inline]
fn should_use_space_label(at_start: bool, cur: u8, next: u8) -> bool {
    cur == b' ' && (at_start || next == 0)
}

#[inline]
fn special_part_highlight(cells: i32, cluster_len: i32, special_hl: i32) -> i32 {
    if cells > 1 && cluster_len <= 1 {
        special_hl
    } else {
        0
    }
}

fn out_special_bytes(bytes: &[u8], spaces: bool, maximum: i32) -> i32 {
    let mut pos = 0usize;
    let mut result = 0;
    while pos < bytes.len() {
        let mut trans = [0u8; 16];
        let key_part;
        let part_bytes: &[u8] = if should_use_space_label(
            pos == 0,
            bytes[pos],
            bytes.get(pos + 1).copied().unwrap_or(0),
        ) {
            pos += 1;
            b"<Space>"
        } else {
            let (consumed, part) = special_text_slice(&bytes[pos..], spaces, false);
            pos += consumed.max(1);
            key_part = part;
            key_part.as_bytes()
        };
        let part_bytes: &[u8] = if part_bytes.len() == 1 {
            let n = translated_copy(i32::from(part_bytes[0]), true, &mut trans);
            &trans[..n]
        } else {
            part_bytes
        };
        let cells = string_cells_slice(part_bytes);
        if maximum > 0 && result + cells >= maximum {
            break;
        }
        puts_bytes(
            part_bytes,
            special_part_highlight(
                cells,
                cluster_slice(part_bytes, false),
                host::highlights()[0],
            ),
            false,
        );
        result += cells;
    }
    result
}
/// Pure Safe Rust split-width calculation for `msg_outtrans_long` middle-ellipsis truncation.
/// Returns `Some(half_len)` when the string should be truncated as `prefix + "..." + suffix`.
#[inline]
fn plan_out_long_split(length: i32, room: i32, ext_messages: bool) -> Option<i32> {
    if !ext_messages && length > room && room >= 20 {
        Some((room - 3) / 2)
    } else {
        None
    }
}

fn out_long_bytes(bytes: &[u8], highlight: i32) {
    let length = bytes.len() as i32;
    let room = host::columns_val() - reovim_base::editor_globals::msg_col();
    let shown = if let Some(half) = plan_out_long_split(length, room, host::ui_ext_messages()) {
        outtrans_bytes(&bytes[..half as usize], highlight, false);
        puts_bytes(b"...", host::highlights()[0], false);
        half
    } else {
        length
    };
    outtrans_bytes(&bytes[(length - shown) as usize..], highlight, false);
}
pub fn msg_puts_hl_bytes(bytes: &[u8], highlight: i32, history: bool) {
    puts_bytes(bytes, highlight, history);
}
pub fn msg_outtrans_bytes(bytes: &[u8], highlight: i32, history: bool) -> i32 {
    outtrans_bytes(bytes, highlight, history)
}
pub(crate) fn msg_ext_set_kind_cstr(kind: &core::ffi::CStr) {
    set_kind(kind.as_ptr().cast());
}
pub fn msg_putchar_safe(code: i32) {
    put_character(code, 0);
}
/// Puts the cursor where the next message starts.
pub fn msg_start_safe() {
    start();
}
/// Clears the rest of the message area, unless messages are silent.
pub fn msg_clr_eos_safe() {
    if reovim_base::editor_globals::msg_silent() == 0 {
        clear_eos();
    }
}
/// Counts the lines for the more prompt from here.
pub fn msg_starthere_safe() {
    reovim_base::editor_globals::set_lines_left(reovim_base::editor_globals::cmdline_row());
    reovim_base::editor_globals::set_msg_didany(false);
}
/// Reports `n` lines more, or fewer, as 'report' asks for.
pub fn msgmore_safe(n: i32) {
    more_lines(n);
}
pub fn msg_outnum_safe(number: i32) {
    out_number(number);
}
pub(crate) fn msg_delay(milliseconds: u64, ignore: bool) {
    delay(milliseconds, ignore);
}
export!(reovim_msg_puts,(text:*const u8)->(), {
    puts_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), 0, false);
});
export!(reovim_msg_puts_hl,(text:*const u8,highlight:i32,history:bool)->(), {
    puts_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), highlight, history);
});
/// Puts a title message; an external message UI drops its leading newline.
pub fn msg_puts_title_bytes(bytes: &[u8]) {
    let bytes = if host::ui_ext_messages() {
        bytes.strip_prefix(b"\n").unwrap_or(bytes)
    } else {
        bytes
    };
    puts_bytes(bytes, host::highlights()[1], false);
}
export!(reovim_msg_puts_title,(text:*const u8)->(), {
    msg_puts_title_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes());
});
export!(safe reovim_msg_putchar,(code:i32)->(), {put_character(code,0)});
export!(safe reovim_msg_putchar_hl,(code:i32,highlight:i32)->(), {put_character(code,highlight)});
export!(safe reovim_msg_outnum,(number:i32)->(), {out_number(number)});
export!(reovim_msg_outtrans,(text:*const u8,highlight:i32,history:bool)->i32, {
    outtrans_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), highlight, history)
});
export!(reovim_msg_outtrans_len,(text:*const u8,length:i32,highlight:i32,history:bool)->i32, {
    if length < 0 {
        let saved = reovim_base::editor_globals::got_int();
        reovim_base::editor_globals::set_got_int(false);
        if history {
            add_history_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), highlight);
        }
        if !reovim_base::editor_globals::got_int() {
            deliver_bytes(&[], highlight, history, *text == 0);
        }
        reovim_base::editor_globals::set_got_int(reovim_base::editor_globals::got_int() | saved);
        0
    } else {
        let slice = core::slice::from_raw_parts(text, length as usize);
        outtrans_part(slice, highlight, history, length == 0 && *text == 0)
    }
});
export!(reovim_msg_outtrans_one,(text:*const u8,highlight:i32,history:bool)->*const u8, {
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    let n = cluster_slice(bytes, false);
    if n > 1 {
        outtrans_bytes(&bytes[..n as usize], highlight, history);
        text.add(n as usize)
    } else {
        let mut trans = [0u8; 16];
        let tlen = translated_copy(i32::from(*text), true, &mut trans);
        puts_bytes(&trans[..tlen], highlight, history);
        text.add(1)
    }
});
export!(reovim_msg_outtrans_special,(text:*const u8,spaces:bool,maximum:i32)->i32, {
    if text.is_null() {
        0
    } else {
        out_special_bytes(
            core::ffi::CStr::from_ptr(text.cast()).to_bytes(),
            spaces,
            maximum,
        )
    }
});
export!(reovim_msg_outtrans_long,(text:*const u8,highlight:i32)->(), {
    out_long_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), highlight);
});

fn empty_array() -> crate::script::api_object::ApiArray {
    crate::script::api_object::ApiArray {
        size: 0,
        capacity: 0,
        items: ptr::null_mut(),
    }
}
/// Copies `src` into a freshly C-allocated (`xmalloc`) array and returns `(items, size, capacity)`.
/// Returns `(null, 0, 0)` when `src` is empty.
fn alloc_c_slice<T: Copy>(src: &[T]) -> (*mut T, usize, usize) {
    if src.is_empty() {
        return (ptr::null_mut(), 0, 0);
    }
    let byte_len = core::mem::size_of_val(src);
    // SAFETY: `byte_len > 0` and `src` is valid for `src.len()` contiguous `Copy` items; ownership transfers to C `free`.
    let dst = unsafe {
        let dst = crate::allocation::xmalloc(byte_len).cast::<T>();
        ptr::copy_nonoverlapping(src.as_ptr(), dst, src.len());
        dst
    };
    (dst, src.len(), src.len())
}

/// Allocates a C-owned (`xmalloc`) NUL-terminated copy of `bytes` (always non-null).
fn alloc_c_cstr(bytes: &[u8]) -> *mut u8 {
    // SAFETY: `bytes` is readable for `bytes.len()` bytes; `reovim_xmemdupz` allocates `len + 1` NUL-terminated bytes.
    unsafe { crate::allocation::reovim_xmemdupz(bytes.as_ptr().cast(), bytes.len()).cast() }
}

/// Allocates a C-owned NUL-terminated `ApiString` copy of `bytes` (or an empty null `ApiString`).
fn alloc_api_string(bytes: &[u8]) -> ApiString {
    if bytes.is_empty() {
        return ApiString {
            data: ptr::null_mut(),
            size: 0,
        };
    }
    ApiString {
        data: alloc_c_cstr(bytes),
        size: bytes.len(),
    }
}
#[inline]
const fn nil_object() -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: retired::K_OBJECT_TYPE_NIL,
        data: crate::script::api_object::ApiData { integer: 0 },
    }
}

#[inline]
const fn integer(value: i64) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: retired::K_OBJECT_TYPE_INTEGER,
        data: crate::script::api_object::ApiData { integer: value },
    }
}

#[inline]
const fn dict_object(
    dict: crate::script::api_object::ApiDict,
) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: retired::K_OBJECT_TYPE_DICT,
        data: crate::script::api_object::ApiData { dict },
    }
}

#[inline]
fn api_object_integer(obj: crate::script::api_object::ApiObject) -> Option<i64> {
    if obj.kind == retired::K_OBJECT_TYPE_INTEGER {
        // SAFETY: `kind == K_OBJECT_TYPE_INTEGER` guarantees `data.integer` is the active union arm.
        Some(unsafe { obj.data.integer })
    } else {
        None
    }
}

#[inline]
fn next_ext_message_id(
    current: crate::script::api_object::ApiObject,
    cur_next: i64,
) -> (i64, crate::script::api_object::ApiObject) {
    let updated_next = cur_next + i64::from(api_object_integer(current) == Some(cur_next));
    (updated_next, integer(updated_next))
}

#[inline]
fn api_string_cstr(text: &'static core::ffi::CStr) -> ApiString {
    ApiString {
        data: text.as_ptr().cast::<u8>().cast_mut(),
        size: text.to_bytes().len(),
    }
}
#[inline]
fn api_string_opt_cstr(text: Option<&core::ffi::CStr>) -> ApiString {
    match text {
        Some(cstr) => ApiString {
            data: cstr.as_ptr().cast::<u8>().cast_mut(),
            size: cstr.to_bytes().len(),
        },
        None => ApiString {
            data: ptr::null_mut(),
            size: 0,
        },
    }
}
fn init_chunks() -> *mut crate::script::api_object::ApiArray {
    let chunks = EXT_CHUNKS.with(|cell| cell.borrow_mut().take_chunks());
    reovim_base::editor_globals::set_msg_col(0);
    let mut entries = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let text_len = chunk.text.len().saturating_sub(1);
        let pair = [
            integer(i64::from(chunk.attr)),
            string_object(alloc_api_string(&chunk.text[..text_len])),
            integer(i64::from(chunk.highlight)),
        ];
        let (items, size, capacity) = alloc_c_slice(&pair);
        entries.push(array_object(crate::script::api_object::ApiArray {
            size,
            capacity,
            items,
        }));
    }
    let (items, size, capacity) = alloc_c_slice(&entries);
    let out = crate::script::api_object::ApiArray {
        size,
        capacity,
        items,
    };
    alloc_c_slice(&[out]).0
}
fn emit_chunk() {
    EXT_CHUNKS.with(|cell| cell.borrow_mut().finish_current());
}
fn flush_external() {
    if !host::ui_ext_messages() {
        host::kind().store(ptr::null_mut(), core::sync::atomic::Ordering::Relaxed);
        return;
    }
    if reovim_base::editor_globals::msg_ext_skip_flush() {
        return;
    }
    emit_chunk();
    let chunks = EXT_CHUNKS.with(|cell| cell.borrow_mut().take_chunks());
    if !chunks.is_empty() {
        reovim_base::editor_globals::set_msg_col(0);
        with_ext_chunks_api_array(&chunks, |content| {
            host::with_atomic_cstr(host::kind(), |kind| {
                host::with_atomic_cstr(host::trigger(), |trigger| {
                    host::ui_msg_show(
                        api_string_opt_cstr(kind),
                        content,
                        reovim_base::editor_globals::msg_ext_overwrite(),
                        host::history_added().load(core::sync::atomic::Ordering::Relaxed),
                        host::append().load(core::sync::atomic::Ordering::Relaxed),
                        host::get_message_id(),
                        api_string_opt_cstr(trigger),
                    );
                });
            });
        });
        if !host::history_added().load(core::sync::atomic::Ordering::Relaxed) {
            let history_chunks = chunks
                .into_iter()
                .map(|chunk| HistoryChunk {
                    text: chunk.text,
                    highlight: chunk.highlight,
                })
                .collect();
            push_history_chunks(history_chunks, true);
        }
        reovim_base::editor_globals::set_msg_ext_overwrite(false);
        host::history_added().store(false, core::sync::atomic::Ordering::Relaxed);
        host::append().store(false, core::sync::atomic::Ordering::Relaxed);
        host::kind().store(ptr::null_mut(), core::sync::atomic::Ordering::Relaxed);
        let cur_next = host::next_id().load(core::sync::atomic::Ordering::Relaxed);
        let (updated_next, next_obj) = next_ext_message_id(host::get_message_id(), cur_next);
        host::next_id().store(updated_next, core::sync::atomic::Ordering::Relaxed);
        host::set_message_id(next_obj);
    }
}
fn flush_showmode() {
    let has_pending = EXT_CHUNKS.with(|cell| cell.borrow().has_pending());
    if host::ui_ext_messages()
        && (has_pending || host::showmode_clear().load(core::sync::atomic::Ordering::Relaxed))
    {
        host::showmode_clear().store(has_pending, core::sync::atomic::Ordering::Relaxed);
        emit_chunk();
        let chunks = EXT_CHUNKS.with(|cell| cell.borrow_mut().take_chunks());
        reovim_base::editor_globals::set_msg_col(0);
        with_ext_chunks_api_array(&chunks, |content| {
            // SAFETY: Main-thread UI callback with borrowed `EXT_CHUNKS` `ApiArray`.
            unsafe {
                retired::ui_call_msg_showmode(content);
            }
        });
    }
}
fn use_printf() -> bool {
    !reovim_base::editor_globals::embedded_mode()
        && host::ui_count_val() == 0
        && !host::ui_ext_messages()
}
fn deliver_bytes(bytes: &[u8], highlight: i32, history: bool, empty_cstr: bool) {
    debug_assert!(!bytes.contains(&0));
    if !bytes.is_empty() || empty_cstr {
        redirect_bytes(bytes);
    }
    if reovim_base::editor_globals::msg_silent() != 0 || (bytes.is_empty() && empty_cstr) {
        if bytes.is_empty() && empty_cstr && host::ui_ext_messages() {
            flush_external();
            host::ui_msg_show(
                api_string_cstr(c"empty"),
                empty_array(),
                false,
                false,
                false,
                integer(-1),
                ApiString {
                    data: ptr::null_mut(),
                    size: 0,
                },
            );
            reovim_base::editor_globals::set_cmdline_was_last_drawn(false);
        }
        return;
    }
    if history {
        add_history_bytes(bytes, highlight);
    }
    let overflow = !host::ui_ext_messages()
        && reovim_base::editor_globals::msg_scrolled() > i32::from(host::command_height_val() == 0);
    if overflow && !reovim_base::editor_globals::msg_scrolled_ign() && bytes != b"\r" {
        host::set_wait_return(true);
    }
    reovim_base::editor_globals::set_msg_didany(true);
    if use_printf() {
        let column = reovim_base::editor_globals::msg_col();
        console_bytes(bytes);
        if reovim_base::editor_globals::headless_mode() {
            reovim_base::editor_globals::set_msg_col(column);
        }
    }
    if !use_printf()
        || (reovim_base::editor_globals::headless_mode() && host::default_grid_has_chars())
    {
        display_bytes(bytes, highlight, false);
    }
    reovim_base::editor_globals::set_need_fileinfo(false);
}

export!(safe reovim_msg_ext_init_chunks,()->*mut crate::script::api_object::ApiArray, {init_chunks()});
pub extern "C-unwind" fn reovim_msg_ext_emit_chunk() {
    emit_chunk();
}
export!(safe reovim_msg_ext_ui_flush,()->(), {flush_external()});
export!(safe reovim_msg_ext_flush_showmode,()->(), {flush_showmode()});
export!(reovim_msg_puts_len,(text:*const u8,length:isize,highlight:i32,history:bool)->(), {
    let bytes = cstr_bounded_bytes(text, length);
    deliver_bytes(bytes, highlight, history, *text == 0);
});
pub extern "C-unwind" fn reovim_msg_use_printf() -> i32 {
    i32::from(use_printf())
}

fn verbose_open() -> i32 {
    if host::verbose_stream()
        .load(core::sync::atomic::Ordering::Relaxed)
        .is_null()
        && !host::verbose_opened().load(core::sync::atomic::Ordering::Relaxed)
    {
        host::verbose_opened().store(true, core::sync::atomic::Ordering::Relaxed);
        let path = host::read_global(host::verbose_file());
        // SAFETY: `path` is the live NUL-terminated `p_vfile` option string.
        let stream = unsafe {
            let stream = retired::os_fopen(path, c"a".as_ptr().cast());
            if stream.is_null() {
                typed_error(reovim_base::errors::E_NOTOPEN.as_ptr().cast(), path, false);
            }
            stream
        };
        host::verbose_stream().store(stream, core::sync::atomic::Ordering::Relaxed);
        if stream.is_null() {
            return 0;
        }
    }
    1
}
fn verbose_stop() {
    let stream =
        host::verbose_stream().swap(ptr::null_mut(), core::sync::atomic::Ordering::Relaxed);
    if !stream.is_null() {
        // SAFETY: `stream` was opened by `os_fopen` and swapped out exclusively once.
        unsafe { retired::fclose(stream) };
    }
    host::verbose_opened().store(false, core::sync::atomic::Ordering::Relaxed);
}
fn redirecting() -> bool {
    host::has_redirect_file()
        || host::has_verbose_file()
        || reovim_base::editor_globals::redir_reg() != 0
        || (reovim_base::editor_globals::redir_vname() != 0)
        || host::has_capture()
}
#[inline]
fn advance_redirection_column(b: u8) {
    if b == b'\r' || b == b'\n' {
        host::redirection_column().store(0, core::sync::atomic::Ordering::Relaxed);
    } else if b == b'\t' {
        let col = host::redirection_column().load(core::sync::atomic::Ordering::Relaxed);
        host::redirection_column().store(col + 8 - col % 8, core::sync::atomic::Ordering::Relaxed);
    } else {
        host::redirection_column().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }
}

fn redirect_bytes(bytes: &[u8]) {
    let bytes = match bytes.iter().position(|&b| b == 0) {
        Some(i) => &bytes[..i],
        None => bytes,
    };
    if reovim_base::editor_globals::redir_off() {
        return;
    }
    if host::has_verbose_file()
        && host::verbose_stream()
            .load(core::sync::atomic::Ordering::Relaxed)
            .is_null()
    {
        verbose_open();
    }
    if !redirecting() {
        return;
    }
    // SAFETY: Main-thread message redirection targets and C-ABI upcalls uphold Neovim invariants.
    unsafe {
        let first = bytes.first().copied().unwrap_or(0);
        if first != b'\n' && first != b'\r' {
            while host::redirection_column().load(core::sync::atomic::Ordering::Relaxed)
                < reovim_base::editor_globals::msg_col()
            {
                let capture = host::read_global(host::capture());
                if !capture.is_null() {
                    crate::garray::reovim_ga_concat_len(capture, c" ".as_ptr().cast(), 1);
                }
                if reovim_base::editor_globals::redir_reg() != 0 {
                    crate::upcalls_l5_input::reovim_upcall_l5i_reg_write_contents(
                        reovim_base::editor_globals::redir_reg(),
                        c" ".as_ptr().cast(),
                        1,
                        1,
                    );
                } else if reovim_base::editor_globals::redir_vname() != 0 {
                    crate::upcalls_l4_eval::reovim_upcall_l4e_p_var_redir_str(
                        c" ".as_ptr().cast(),
                        -1,
                    );
                } else {
                    let redir = host::read_global(host::redirect_file());
                    if !redir.is_null() {
                        retired::fputs(c" ".as_ptr().cast(), redir);
                    }
                }
                let verbose_fd = host::verbose_stream().load(core::sync::atomic::Ordering::Relaxed);
                if !verbose_fd.is_null() {
                    retired::fputs(c" ".as_ptr().cast(), verbose_fd);
                }
                host::redirection_column().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            }
        }
        let capture = host::read_global(host::capture());
        if !capture.is_null() {
            crate::garray::reovim_ga_concat_len(capture, bytes.as_ptr(), bytes.len());
        }
        if reovim_base::editor_globals::redir_reg() != 0 {
            crate::upcalls_l5_input::reovim_upcall_l5i_reg_write_contents(
                reovim_base::editor_globals::redir_reg(),
                bytes.as_ptr(),
                bytes.len() as isize,
                1,
            );
        }
        if reovim_base::editor_globals::redir_vname() != 0 {
            crate::upcalls_l4_eval::reovim_upcall_l4e_p_var_redir_str(
                bytes.as_ptr(),
                bytes.len() as i32,
            );
        }
        let redir = host::read_global(host::redirect_file());
        for &b in bytes {
            if reovim_base::editor_globals::redir_reg() == 0
                && reovim_base::editor_globals::redir_vname() == 0
                && capture.is_null()
                && !redir.is_null()
            {
                retired::fputc((b as i8) as i32, redir);
            }
            let verbose_fd = host::verbose_stream().load(core::sync::atomic::Ordering::Relaxed);
            if !verbose_fd.is_null() {
                retired::fputc((b as i8) as i32, verbose_fd);
            }
            advance_redirection_column(b);
        }
    }
    if reovim_base::editor_globals::msg_silent() != 0 {
        reovim_base::editor_globals::set_msg_col(
            host::redirection_column().load(core::sync::atomic::Ordering::Relaxed),
        );
    }
}

fn console_bytes(bytes: &[u8]) {
    let bytes = match bytes.iter().position(|&b| b == 0) {
        Some(i) => &bytes[..i],
        None => bytes,
    };
    // SAFETY: Main-thread message subsystem state and print callback/stdio streams uphold Neovim invariants.
    unsafe {
        if (*host::print_callback()).kind != 0 {
            let mut cstr_buf = Vec::with_capacity(bytes.len() + 1);
            cstr_buf.extend_from_slice(bytes);
            cstr_buf.push(0);
            let mut argument = crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: cstr_buf.as_mut_ptr(),
                },
            };
            let mut result = crate::value::Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload { number: 0 },
            };
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_call(
                host::print_callback(),
                1,
                &mut argument,
                &mut result,
            );
            let cleared = crate::value::control::reovim_value_clear_full(&mut result);
            debug_assert_eq!(cleared, 1);
            return;
        }
        let mut pos = 0usize;
        while pos < bytes.len() {
            let rest = &bytes[pos..];
            let (length, code) = crate::utf8::decode_with_length_slice(rest);
            let length = length.clamp(1, rest.len());
            if !(reovim_base::editor_globals::silent_mode() && host::verbose_level_val() == 0) {
                let mut buffer = [0u8; 8];
                let offset = usize::from(
                    rest[0] == b'\n'
                        && !reovim_base::editor_globals::info_message()
                        && !reovim_base::editor_globals::silent_mode()
                        && !reovim_base::editor_globals::headless_mode(),
                );
                if offset != 0 {
                    buffer[0] = b'\r';
                }
                let copy_len = length.min(buffer.len() - 1 - offset);
                buffer[offset..offset + copy_len].copy_from_slice(&rest[..copy_len]);
                buffer[offset + copy_len] = 0;
                retired::fputs(
                    buffer.as_ptr(),
                    if reovim_base::editor_globals::info_message() {
                        host::read_global(host::standard_out())
                    } else {
                        host::read_global(host::standard_error())
                    },
                );
            }
            let cells = host::char2cells(code);
            if rest[0] == b'\r' || rest[0] == b'\n' {
                reovim_base::editor_globals::set_msg_col(0);
                reovim_base::editor_globals::set_msg_didout(false);
            } else {
                reovim_base::editor_globals::set_msg_col(
                    reovim_base::editor_globals::msg_col() + cells,
                );
                reovim_base::editor_globals::set_msg_didout(true);
            }
            pos += length;
        }
    }
}

export!(safe reovim_verbose_open,()->i32, {verbose_open()});
export!(safe reovim_verbose_stop,()->(), {verbose_stop()});
pub extern "C-unwind" fn reovim_redirecting() -> i32 {
    i32::from(redirecting())
}
export!(reovim_redir_write,(text:*const u8,maximum:isize)->(), {
    if maximum != 0 && !reovim_base::editor_globals::redir_off() {
        redirect_bytes(cstr_bounded_bytes(text, maximum));
    }
});
export!(reovim_msg_puts_printf,(text:*const u8,maximum:isize)->(), {
    console_bytes(cstr_bounded_bytes(text, maximum));
});

fn grid_highlight() -> i32 {
    host::default_hl_msg()
}
fn position_event(row: i32, scrolled: bool) {
    let separator = crate::value::window::host::curwin_live()
        .map_or(0, |w| w.read(reovim_base::typed_refs::win::FILL_MSGSEP));
    // SAFETY: Main-thread message grid and UI callback uphold Neovim invariants.
    unsafe {
        let g = host::message_grid();
        let mut bytes = [0u8; 32];
        let size =
            crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(bytes.as_mut_ptr(), separator);
        retired::ui_call_msg_set_pos(
            i64::from((*g).handle),
            i64::from(row),
            scrolled,
            ApiString {
                data: bytes.as_mut_ptr(),
                size,
            },
            i64::from((*g).zindex),
            (*g).comp_index as i32 as i64,
        );
        (*g).pending_comp_index_update = false;
    }
}
fn set_position(row: i32, scrolled: bool) {
    if !host::message_grid_ref().is_some_and(|g| g.throttled) {
        position_event(row, scrolled);
        host::position_flushed().store(row, core::sync::atomic::Ordering::Relaxed);
    }
    reovim_base::editor_globals::set_msg_grid_pos(row);
    if host::message_grid_ref().is_some_and(|g| !g.chars.is_null()) {
        host::set_view_row(-row);
    }
}
fn use_grid() -> bool {
    host::default_grid_has_chars() && !host::ui_ext_messages()
}
fn validate_grid() {
    // SAFETY: Main-thread message grid and L6 grid/UI upcalls uphold Neovim invariants.
    unsafe {
        let g = host::message_grid();
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_assign_handle(g);
        let allocate = use_grid();
        let maximum = host::rows_val() - host::command_height_val() as i32;
        if allocate
            && ((*g).rows != host::rows_val()
                || (*g).cols != host::columns_val()
                || (*g).chars.is_null())
        {
            let rows = host::rows_val();
            let cols = host::columns_val();
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_alloc(g, rows, cols, false, true);
            (*g).zindex = retired::K_ZINDEX_MESSAGES;
            reovim_base::allocation::ops::free((*g).dirty_col.cast());
            (*g).dirty_col =
                reovim_base::allocation::ops::calloc(rows as usize, core::mem::size_of::<i32>())
                    .cast();
            let position = if host::state_val() & retired::MODE_ASKMORE != 0 {
                0
            } else {
                (maximum - reovim_base::editor_globals::msg_scrolled()).max(0)
            };
            (*g).throttled = false;
            set_position(position, reovim_base::editor_globals::msg_scrolled() != 0);
            crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_put_grid(
                g,
                position,
                0,
                (*g).rows,
                (*g).cols,
                false,
                true,
            );
            crate::upcalls_l6_ui::reovim_upcall_l6u_c_grid_resize(
                i64::from((*g).handle),
                i64::from((*g).cols),
                i64::from((*g).rows),
            );
            reovim_base::editor_globals::set_msg_scrolled_at_flush(
                reovim_base::editor_globals::msg_scrolled(),
            );
            (*g).mouse_enabled = false;
            (*host::view()).target = g;
        } else if !allocate && !(*g).chars.is_null() {
            crate::upcalls_l6_grid::reovim_upcall_l6g_ui_comp_remove_grid(g);
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_free(g);
            reovim_base::allocation::ops::free((*g).dirty_col.cast());
            (*g).dirty_col = ptr::null_mut();
            retired::ui_call_grid_destroy(i64::from((*g).handle));
            (*g).throttled = false;
            host::set_view_row(0);
            (*host::view()).target = host::default_grid_ptr();
            reovim_base::editor_globals::set_redraw_cmdline(true);
        } else if !(*g).chars.is_null()
            && reovim_base::editor_globals::msg_scrolled() == 0
            && reovim_base::editor_globals::msg_grid_pos() != maximum
        {
            let diff = reovim_base::editor_globals::msg_grid_pos() - maximum;
            set_position(maximum, false);
            if diff > 0 {
                host::grid_clear(
                    host::rows_val() - diff,
                    host::rows_val(),
                    0,
                    host::columns_val(),
                );
            }
        }
        if !(*g).chars.is_null()
            && reovim_base::editor_globals::msg_scrolled() == 0
            && reovim_base::editor_globals::cmdline_row()
                < reovim_base::editor_globals::msg_grid_pos()
        {
            reovim_base::editor_globals::set_cmdline_row(
                reovim_base::editor_globals::msg_grid_pos(),
            );
        }
    }
}
fn scroll_size() -> i32 {
    let scrolled = reovim_base::editor_globals::msg_scrolled();
    let ch = host::command_height_val();
    scrolled + ch as i32 + i32::from(ch > 0 || scrolled > 1)
}
fn throttle() -> bool {
    use_grid()
        && !reovim_base::editor_globals::RDB_FLAGS.intersects(retired::K_OPT_RDB_FLAG_NOTHROTTLE)
}
fn scroll_up(may_throttle: bool, zero: bool) {
    // SAFETY: Main-thread message grid and L6 grid upcalls uphold Neovim invariants.
    unsafe {
        let g = host::message_grid();
        if may_throttle && throttle() {
            (*g).throttled = true;
        }
        reovim_base::editor_globals::set_msg_did_scroll(true);
        if reovim_base::editor_globals::msg_grid_pos() > 0 {
            set_position(reovim_base::editor_globals::msg_grid_pos() - 1, !zero);
            if zero && !(*g).chars.is_null() {
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear_line(
                    g,
                    *(*g).line_offset,
                    (*g).cols,
                    false,
                );
            }
        } else {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_del_lines(
                g,
                0,
                1,
                (*g).rows,
                0,
                (*g).cols,
            );
            if (*g).rows > 0 && !(*g).dirty_col.is_null() {
                let dirty = core::slice::from_raw_parts_mut((*g).dirty_col, (*g).rows as usize);
                dirty.copy_within(1.., 0);
                dirty[(*g).rows as usize - 1] = 0;
            }
        }
        host::grid_clear(
            host::rows_val() - 1,
            host::rows_val(),
            0,
            host::columns_val(),
        );
    }
}
fn scroll_flush() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let g = host::message_grid();
        if (*g).throttled {
            (*g).throttled = false;
            let pos = reovim_base::editor_globals::msg_grid_pos();
            let rows = host::rows_val();
            let position_delta =
                host::position_flushed().load(core::sync::atomic::Ordering::Relaxed) - pos;
            debug_assert!(position_delta >= 0);
            let delta = (reovim_base::editor_globals::msg_scrolled()
                - reovim_base::editor_globals::msg_scrolled_at_flush())
            .min((*g).rows);
            if position_delta > 0 {
                position_event(pos, true);
            }
            let scroll =
                delta - position_delta - reovim_base::editor_globals::msg_grid_scroll_discount();
            debug_assert!(scroll >= 0);
            if scroll > 0 && pos == 0 {
                crate::upcalls_l6_ui::reovim_upcall_l6u_c_grid_scroll(
                    i64::from((*g).handle),
                    0,
                    i64::from(rows),
                    0,
                    i64::from(host::columns_val()),
                    i64::from(scroll),
                    0,
                );
            }
            let dirty = core::slice::from_raw_parts_mut((*g).dirty_col, (*g).rows as usize);
            for i in (rows - delta.max(1)).max(0)..rows {
                let row = i - pos;
                debug_assert!(row >= 0);
                crate::upcalls_l6_ui::reovim_upcall_l6u_line(
                    g.cast(),
                    row,
                    false,
                    0,
                    dirty[row as usize],
                    (*g).cols,
                    grid_highlight(),
                    false,
                );
                dirty[row as usize] = 0;
            }
        }
    }
    reovim_base::editor_globals::set_msg_scrolled_at_flush(
        reovim_base::editor_globals::msg_scrolled(),
    );
    reovim_base::editor_globals::set_msg_grid_scroll_discount(0);
    host::position_flushed().store(
        reovim_base::editor_globals::msg_grid_pos(),
        core::sync::atomic::Ordering::Relaxed,
    );
}
fn reset_scroll() {
    if host::ui_ext_messages() {
        return;
    }
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let g = host::message_grid();
        (*g).throttled = false;
        set_position(host::rows_val() - host::command_height_val() as i32, false);
        reovim_base::editor_globals::set_clear_cmdline(true);
        if !(*g).chars.is_null() {
            let count = scroll_size().min((*g).rows).max(0) as usize;
            let line_offsets =
                core::slice::from_raw_parts((*g).line_offset, (*g).rows.max(0) as usize);
            for &offset in &line_offsets[..count] {
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear_line(
                    g,
                    offset,
                    (*g).cols,
                    false,
                );
            }
        }
        reovim_base::editor_globals::set_msg_scrolled(0);
        reovim_base::editor_globals::set_msg_scrolled_at_flush(0);
        reovim_base::editor_globals::set_msg_grid_scroll_discount(0);
    }
}
export!(safe reovim_ui_ext_msg_set_pos,(row:i32,scrolled:bool)->(), {position_event(row,scrolled)});
export!(safe reovim_msg_grid_set_pos,(row:i32,scrolled:bool)->(), {set_position(row,scrolled)});
pub extern "C-unwind" fn reovim_msg_use_grid() -> bool {
    use_grid()
}
export!(safe reovim_msg_grid_validate,()->(), {validate_grid()});
export!(safe reovim_msg_line_flush,()->(), {line_flush()});
export!(safe reovim_msg_cursor_goto,(row:i32,col:i32)->(), {cursor_goto(row,col)});
pub extern "C-unwind" fn reovim_msg_scrollsize() -> i32 {
    scroll_size()
}
pub extern "C-unwind" fn reovim_msg_do_throttle() -> bool {
    throttle()
}
export!(safe reovim_msg_scroll_up,(may_throttle:bool,zero:bool)->(), {scroll_up(may_throttle,zero)});
export!(safe reovim_msg_scroll_flush,()->(), {scroll_flush()});
export!(safe reovim_msg_reset_scroll,()->(), {reset_scroll()});
export!(reovim_msg_ui_refresh,()->(), {if host::ui_ext_multigrid() && let Some(g) = host::message_grid_ref() && !g.chars.is_null() {crate::upcalls_l6_ui::reovim_upcall_l6u_c_grid_resize(i64::from(g.handle),i64::from(g.cols),i64::from(g.rows));position_event(reovim_base::editor_globals::msg_grid_pos(),reovim_base::editor_globals::msg_scrolled()!=0);}});
export!(safe reovim_msg_ui_flush,()->(), {if host::ui_ext_multigrid() && host::message_grid_pending_comp_index_update() {position_event(reovim_base::editor_globals::msg_grid_pos(),reovim_base::editor_globals::msg_scrolled()!=0);}});

fn line_flush() {
    let cols = host::message_grid_ref().map_or(0, |g| g.cols);
    // SAFETY: Main-thread message grid line mirror and flush upcalls uphold Neovim invariants.
    unsafe {
        if reovim_base::editor_globals::cmdmsg_rl() {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_mirror(cols);
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush_if_valid_row();
    }
}
fn cursor_goto(row: i32, col: i32) {
    let mut row = row;
    let mut col = if reovim_base::editor_globals::cmdmsg_rl() {
        host::columns_val() - 1 - col
    } else {
        col
    };
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let grid =
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_adjust(host::view(), &mut row, &mut col);
        crate::upcalls_l6_ui::reovim_upcall_l6u_grid_cursor_goto((*grid).handle, row, col);
    }
}
fn check() {
    if !host::ui_ext_messages()
        && reovim_base::editor_globals::msg_row() == host::rows_val() - 1
        && reovim_base::editor_globals::msg_col() >= reovim_base::editor_globals::sc_col()
    {
        host::set_wait_return(true);
        reovim_base::editor_globals::set_redraw_cmdline(true);
    }
}
fn string_cells_slice(bytes: &[u8]) -> i32 {
    if bytes.iter().all(|&b| b < 128) {
        return bytes.len() as i32;
    }
    let mut nul_buf = Vec::with_capacity(bytes.len() + 1);
    nul_buf.extend_from_slice(bytes);
    nul_buf.push(0);
    // SAFETY: `nul_buf` is NUL-terminated; `reovim_width_options` and callbacks are main-thread static.
    unsafe {
        let width = crate::value::mbyte::retired::reovim_width_options();
        crate::unicode::reovim_string_cells(
            nul_buf.as_ptr(),
            bytes.len(),
            true,
            &width,
            crate::options::host::unicode_property(),
            host::breaks(),
            host::arabic_bidi_active(),
        ) as i32
    }
}

enum DisplaySource<'a> {
    Borrowed(&'a [u8]),
    Owned(Vec<u8>),
}

impl DisplaySource<'_> {
    #[inline]
    fn as_bytes(&self) -> &[u8] {
        match self {
            Self::Borrowed(s) => s,
            Self::Owned(v) => v.as_slice(),
        }
    }
}

fn display_bytes(bytes: &[u8], highlight: i32, recurse: bool) {
    let bytes = match bytes.iter().position(|&b| b == 0) {
        Some(i) => &bytes[..i],
        None => bytes,
    };
    let mut saved_column = reovim_base::editor_globals::msg_col();
    let attr = host::syn_id2attr(highlight);
    reovim_base::editor_globals::set_did_wait_return(false);
    if host::ui_ext_messages() {
        EXT_CHUNKS.with(|cell| cell.borrow_mut().append(attr, highlight, bytes));
        let last = bytes.iter().rposition(|&b| b == b'\n');
        let tail = last.map_or(bytes, |i| &bytes[i + 1..]);
        let col = string_cells_slice(tail);
        reovim_base::editor_globals::set_msg_col(
            if last.is_some() {
                0
            } else {
                reovim_base::editor_globals::msg_col()
            } + col,
        );
        return;
    }
    // SAFETY: Main-thread message grid and L6 grid/UI upcalls uphold Neovim invariants.
    unsafe {
        let print_attr =
            crate::upcalls_l4_display::reovim_upcall_l4d_hl_combine_attr(grid_highlight(), attr);
        validate_grid();
        reovim_base::editor_globals::set_cmdline_was_last_drawn(
            reovim_base::editor_globals::redrawing_cmdline(),
        );
        let mut pending = -1;
        let mut source = DisplaySource::Borrowed(bytes);
        let mut pos = 0usize;
        let mut saved_start = 0usize;
        loop {
            if reovim_base::editor_globals::msg_col() >= host::columns_val() {
                if reovim_base::option_values::MORE.get() && !recurse {
                    let chunk = &source.as_bytes()[saved_start..pos];
                    SCROLLBACK.with(|sb| {
                        sb.borrow_mut()
                            .store_bytes(chunk, highlight, saved_column, true);
                    });
                    saved_start = pos;
                    saved_column = 0;
                }
                if reovim_base::editor_globals::msg_no_more()
                    && reovim_base::editor_globals::lines_left() == 0
                {
                    break;
                }
                reovim_base::editor_globals::set_msg_col(0);
                reovim_base::editor_globals::set_msg_row(
                    reovim_base::editor_globals::msg_row() + 1,
                );
                reovim_base::editor_globals::set_msg_didout(false);
            }
            if reovim_base::editor_globals::msg_row() >= host::rows_val() {
                reovim_base::editor_globals::set_msg_row(host::rows_val() - 1);
                if reovim_base::editor_globals::msg_no_more()
                    && reovim_base::editor_globals::lines_left() == 0
                {
                    break;
                }
                if !recurse {
                    if pending >= 0 {
                        line_flush();
                        pending = -1;
                    }
                    scroll_up(true, false);
                    increment_scrolled();
                    host::set_wait_return(true);
                    reovim_base::editor_globals::set_redraw_cmdline(true);
                    if reovim_base::editor_globals::cmdline_row() > 0
                        && !reovim_base::editor_globals::exmode_active()
                    {
                        reovim_base::editor_globals::set_cmdline_row(
                            reovim_base::editor_globals::cmdline_row() - 1,
                        );
                    }
                    if reovim_base::editor_globals::lines_left() > 0 {
                        reovim_base::editor_globals::set_lines_left(
                            reovim_base::editor_globals::lines_left() - 1,
                        );
                    }
                    if reovim_base::option_values::MORE.get()
                        && reovim_base::editor_globals::lines_left() == 0
                        && host::state_val() != retired::MODE_HITRETURN
                        && !reovim_base::editor_globals::msg_no_more()
                        && !reovim_base::editor_globals::exmode_active()
                    {
                        if more_prompt(0) {
                            let mut buf = CONFIRM.with(|c| c.borrow().buttons_or_empty());
                            let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                            buf.truncate(nul);
                            source = DisplaySource::Owned(buf);
                            pos = 0;
                            saved_start = 0;
                        }
                        if reovim_base::editor_globals::quit_more() {
                            return;
                        }
                    }
                }
            }
            if pos >= source.as_bytes().len() {
                break;
            }
            let cur_byte = source.as_bytes()[pos];
            if reovim_base::editor_globals::msg_row() != pending
                && (cur_byte >= 0x20 || cur_byte == b'\t')
            {
                if pending >= 0 {
                    line_flush();
                }
                crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(
                    host::view(),
                    reovim_base::editor_globals::msg_row(),
                );
                pending = reovim_base::editor_globals::msg_row();
            }
            if cur_byte >= 0x20 {
                let rest = &source.as_bytes()[pos..];
                let mut cells = unicode_cells_slice(rest);
                let len = cluster_slice(rest, true);
                if cells > 1 && reovim_base::editor_globals::msg_col() == host::columns_val() - 1 {
                    let attr = host::default_hl_at(retired::HLF_AT);
                    crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                        reovim_base::editor_globals::msg_col(),
                        c">".as_ptr().cast(),
                        1,
                        attr,
                    );
                    cells = 1;
                } else {
                    crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                        reovim_base::editor_globals::msg_col(),
                        rest.as_ptr(),
                        len,
                        print_attr,
                    );
                    pos += len as usize;
                }
                reovim_base::editor_globals::set_msg_didout(true);
                reovim_base::editor_globals::set_msg_col(
                    reovim_base::editor_globals::msg_col() + cells,
                );
            } else {
                pos += 1;
                match cur_byte {
                    b'\n' => {
                        reovim_base::editor_globals::set_msg_didout(false);
                        reovim_base::editor_globals::set_msg_col(0);
                        reovim_base::editor_globals::set_msg_row(
                            reovim_base::editor_globals::msg_row() + 1,
                        );
                        if reovim_base::option_values::MORE.get() && !recurse {
                            let chunk = &source.as_bytes()[saved_start..pos];
                            SCROLLBACK.with(|sb| {
                                sb.borrow_mut()
                                    .store_bytes(chunk, highlight, saved_column, true);
                            });
                            saved_start = pos;
                            saved_column = 0;
                        }
                    }
                    b'\r' => reovim_base::editor_globals::set_msg_col(0),
                    8 => {
                        if reovim_base::editor_globals::msg_col() != 0 {
                            reovim_base::editor_globals::set_msg_col(
                                reovim_base::editor_globals::msg_col() - 1,
                            );
                        }
                    }
                    b'\t' => loop {
                        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                            reovim_base::editor_globals::msg_col(),
                            c" ".as_ptr().cast(),
                            1,
                            print_attr,
                        );
                        reovim_base::editor_globals::set_msg_col(
                            reovim_base::editor_globals::msg_col() + 1,
                        );
                        if reovim_base::editor_globals::msg_col() == host::columns_val()
                            || reovim_base::editor_globals::msg_col() & 7 == 0
                        {
                            break;
                        }
                    },
                    7 => host::beep(host::shell_bell()),
                    _ => {}
                }
            }
        }
        if pending >= 0 {
            line_flush();
        }
        cursor_goto(
            reovim_base::editor_globals::msg_row(),
            reovim_base::editor_globals::msg_col(),
        );
        if reovim_base::option_values::MORE.get() && !recurse {
            let chunk = &source.as_bytes()[saved_start..pos];
            SCROLLBACK.with(|sb| {
                sb.borrow_mut()
                    .store_bytes(chunk, highlight, saved_column, false);
            });
        }
        check();
    }
}

export!(reovim_msg_puts_display,(text:*const u8,maximum:i32,highlight:i32,recurse:i32)->(), {
    let bytes = cstr_bounded_bytes(text, maximum as isize);
    display_bytes(bytes, highlight, recurse != 0);
});
pub extern "C-unwind" fn reovim_msg_check() {
    check()
}

pub(crate) fn clear_eos() {
    if host::ui_ext_messages() {
        return;
    }
    let columns = host::columns_val();
    let rows = host::rows_val();
    let start = if reovim_base::editor_globals::cmdmsg_rl() {
        0
    } else {
        reovim_base::editor_globals::msg_col()
    };
    let end = if reovim_base::editor_globals::cmdmsg_rl() {
        columns - reovim_base::editor_globals::msg_col()
    } else {
        columns
    };
    if host::message_grid_has_chars()
        && reovim_base::editor_globals::msg_row() < reovim_base::editor_globals::msg_grid_pos()
    {
        validate_grid();
        if reovim_base::editor_globals::msg_row() < reovim_base::editor_globals::msg_grid_pos() {
            reovim_base::editor_globals::set_msg_row(reovim_base::editor_globals::msg_grid_pos());
        }
    }
    let msg_row = reovim_base::editor_globals::msg_row();
    host::grid_clear(msg_row, msg_row + 1, start, end);
    host::grid_clear(msg_row + 1, rows, 0, columns);
    reovim_base::editor_globals::set_redraw_cmdline(true);
    if reovim_base::editor_globals::msg_row() < rows - 1
        || reovim_base::editor_globals::msg_col() == 0
    {
        reovim_base::editor_globals::set_clear_cmdline(false);
        reovim_base::editor_globals::set_mode_displayed(false);
        reovim_base::editor_globals::set_cmdline_was_last_drawn(false);
    }
}
std::thread_local! {
    /// Message redisplayed after the next redraw (`keep_msg`).
    static KEEP_MSG: core::cell::RefCell<Option<std::ffi::CString>> =
        const { core::cell::RefCell::new(None) };
}

/// Copy of the message kept for redisplay after a redraw (`keep_msg`).
pub fn keep_msg() -> Option<std::ffi::CString> {
    KEEP_MSG.with_borrow(Clone::clone)
}

/// Replace the kept message (`keep_msg`) without touching its highlight,
/// returning the previous one.
pub fn replace_keep_msg(text: Option<std::ffi::CString>) -> Option<std::ffi::CString> {
    KEEP_MSG.replace(text)
}

/// Whether `text` is the kept message itself (same storage, as C's
/// `s == keep_msg`), not just equal text.
fn is_keep_msg(text: &core::ffi::CStr) -> bool {
    KEEP_MSG.with_borrow(|kept| kept.as_deref().is_some_and(|k| k.as_ptr() == text.as_ptr()))
}

fn has_keep_msg() -> bool {
    KEEP_MSG.with_borrow(Option::is_some)
}

fn clear_keep_msg_text() {
    replace_keep_msg(None);
}

fn keep_message_bytes(bytes: Option<&[u8]>, highlight: i32) {
    if host::ui_ext_messages() {
        return;
    }
    let stored = (reovim_base::editor_globals::msg_silent() == 0)
        .then_some(bytes)
        .flatten()
        .map(|b| {
            let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
            std::ffi::CString::new(&b[..end]).unwrap_or_default()
        });
    replace_keep_msg(stored);
    host::kept_more().store(false, core::sync::atomic::Ordering::Relaxed);
    reovim_base::editor_globals::set_keep_msg_hl_id(highlight);
}
fn display_scroll_line(row: i32, start_idx: usize) -> Option<usize> {
    let (chunks, next) = SCROLLBACK.with(|sb| sb.borrow().snapshot_line(start_idx));
    for chunk in &chunks {
        reovim_base::editor_globals::set_msg_row(row);
        reovim_base::editor_globals::set_msg_col(chunk.column);
        display_bytes(chunk.bytes(), chunk.highlight, true);
    }
    next
}
export!(safe reovim_msg_clr_eos_force,()->(), {clear_eos()});
export!(safe reovim_msg_clr_eos,()->(), {msg_clr_eos_safe()});
export!(safe reovim_msg_clr_cmdline,()->(), {reovim_base::editor_globals::set_msg_row(reovim_base::editor_globals::cmdline_row());reovim_base::editor_globals::set_msg_col(0);clear_eos();});
export!(safe reovim_msg_starthere,()->(), {msg_starthere_safe()});
export!(safe reovim_msg_advance,(column:i32)->(), {msg_advance_safe(column)});
/// Pads the message line with spaces up to `column` (capped at the last screen column).
pub fn msg_advance_safe(column: i32) {
    if reovim_base::editor_globals::msg_silent() != 0 {
        reovim_base::editor_globals::set_msg_col(column);
        return;
    }
    let target = column.min(host::columns_val() - 1);
    while reovim_base::editor_globals::msg_col() < target {
        put_character(32, 0);
    }
}
export!(reovim_set_keep_msg,(text:*const u8,highlight:i32)->(), {
    let bytes = (!text.is_null()).then(|| core::ffi::CStr::from_ptr(text.cast()).to_bytes());
    keep_message_bytes(bytes, highlight);
});

/// Clears the pending `keep_msg` safely on the editor main thread.
#[inline]
pub fn clear_keep_msg() {
    keep_message_bytes(None, 0);
}

/// Sets `keep_msg` from a NUL-terminated `CStr` safely on the editor main thread.
#[inline]
pub fn set_keep_msg_cstr(text: &core::ffi::CStr, highlight: i32) {
    keep_message_bytes(Some(text.to_bytes()), highlight);
}
pub fn reovim_msg_id_exists(id: i64) -> bool {
    id > 0 && id < host::next_id().load(core::sync::atomic::Ordering::Relaxed)
}

fn more_message(full: bool) {
    let rows = host::rows_val();
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let attr = host::default_hl_at(retired::HLF_M);
        let attr =
            crate::upcalls_l4_display::reovim_upcall_l4d_hl_combine_attr(grid_highlight(), attr);
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_start(host::view(), rows - 1);
        let mut len = crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
            0,
            c"-- More --".as_ptr().cast(),
            -1,
            attr,
        );
        if full {
            len += crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_puts(
                len,
                c" SPACE/d/j: screen/page/line down, b/u/k: up, q: quit "
                    .as_ptr()
                    .cast(),
                -1,
                attr,
            );
        }
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_cursor_goto(len);
        crate::upcalls_l6_grid::reovim_upcall_l6g_grid_line_flush();
    }
}
fn pager_clear(start: i32, end: i32) {
    host::grid_clear(start, end, 0, host::columns_val());
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PagerAction {
    Scroll(i32),
    ScrollToEnd,
    Exit { enter_cmdline: bool },
    ProcessEvents,
    ShowHelp,
}

fn classify_pager_key(code: i32, rows: i32) -> PagerAction {
    if code == 8
        || code == retired::PAGER_KEYS[0]
        || code == i32::from(b'k')
        || code == retired::PAGER_KEYS[1]
    {
        PagerAction::Scroll(-1)
    } else if code == 13 || code == 10 || code == i32::from(b'j') || code == retired::PAGER_KEYS[2]
    {
        PagerAction::Scroll(1)
    } else if code == i32::from(b'u') {
        PagerAction::Scroll(-(rows / 2))
    } else if code == i32::from(b'd') {
        PagerAction::Scroll(rows / 2)
    } else if code == i32::from(b'b') || code == 2 || code == retired::PAGER_KEYS[3] {
        PagerAction::Scroll(-(rows - 1))
    } else if code == 32
        || code == i32::from(b'f')
        || code == 6
        || code == retired::PAGER_KEYS[4]
        || code == retired::PAGER_KEYS[5]
    {
        PagerAction::Scroll(rows - 1)
    } else if code == i32::from(b'g') {
        PagerAction::Scroll(-999999)
    } else if code == i32::from(b'G') {
        PagerAction::ScrollToEnd
    } else if code == i32::from(b':') || code == i32::from(b'q') || code == 3 || code == 27 {
        PagerAction::Exit {
            enter_cmdline: code == i32::from(b':'),
        }
    } else if code == retired::PAGER_KEYS[6] {
        PagerAction::ProcessEvents
    } else {
        PagerAction::ShowHelp
    }
}

fn more_prompt(typed: i32) -> bool {
    let old_state = host::state_val();
    let no_input = reovim_base::editor_globals::headless_mode()
        && !reovim_base::editor_globals::embedded_mode()
        && host::ui_count_val() == 0;
    if no_input
        || host::pager_entered().load(core::sync::atomic::Ordering::Relaxed)
        || (old_state == retired::MODE_HITRETURN && typed == 0)
    {
        return false;
    }
    host::pager_entered().store(true, core::sync::atomic::Ordering::Relaxed);
    let mut used = typed;
    let mut result = false;
    let mut redraw = false;
    let mut last: Option<usize> = None;
    if typed == i32::from(b'G') {
        let rows = host::rows_val();
        last = SCROLLBACK.with(|sb| {
            let sb = sb.borrow();
            let mut cur = sb.last_line_start();
            let mut i = 0;
            while i < rows - 2 {
                let Some(idx) = cur else { break };
                let Some(prev) = sb.prev_line_start(idx) else {
                    break;
                };
                cur = Some(prev);
                i += 1;
            }
            cur
        });
    }
    host::set_state(retired::MODE_ASKMORE);
    host::set_mouse();
    if typed == 0 {
        more_message(false);
    }
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        loop {
            let code = if used != 0 {
                let c = used;
                used = 0;
                c
            } else {
                crate::upcalls_l5_input::reovim_upcall_l5i_prompt_get_keystroke(
                    host::resize_events_ptr(),
                )
            };
            let mut scroll;
            match classify_pager_key(code, host::rows_val()) {
                PagerAction::Scroll(delta) => scroll = delta,
                PagerAction::ScrollToEnd => {
                    scroll = 999999;
                    reovim_base::editor_globals::set_lines_left(999999);
                }
                PagerAction::Exit { enter_cmdline } => {
                    scroll = 0;
                    let confirm_used = CONFIRM.with(|c| c.borrow().is_used());
                    if enter_cmdline && !confirm_used {
                        crate::upcalls_l5_input::reovim_upcall_l5i_buf_typeahead_noflush(
                            i32::from(b':'),
                        );
                        reovim_base::editor_globals::set_cmdline_row(host::rows_val() - 1);
                        reovim_base::editor_globals::set_skip_redraw(true);
                        host::set_wait_return(false);
                    }
                    if confirm_used {
                        result = true;
                    } else {
                        reovim_base::editor_globals::set_got_int(true);
                        reovim_base::editor_globals::set_quit_more(true);
                    }
                    reovim_base::editor_globals::set_lines_left(host::rows_val() - 1);
                }
                PagerAction::ProcessEvents => {
                    retired::multiqueue_process_events(host::resize_events_ptr().cast());
                    redraw = true;
                    scroll = 0;
                }
                PagerAction::ShowHelp => {
                    more_message(true);
                    continue;
                }
            }
            debug_assert!(scroll == 0 || !redraw);
            // Read after the events: one of them may have resized the screen.
            let rows = host::rows_val();
            if scroll != 0 || redraw {
                if scroll < 0 || redraw {
                    let mut chunk = SCROLLBACK.with(|sb| {
                        let sb = sb.borrow();
                        let mut cur = match last {
                            None => sb.last_line_start(),
                            Some(l) => sb.prev_line_start(l),
                        };
                        let mut i = 0;
                        while i < rows - 2 {
                            let Some(idx) = cur else { break };
                            let Some(prev) = sb.prev_line_start(idx) else {
                                break;
                            };
                            cur = Some(prev);
                            i += 1;
                        }
                        cur
                    });
                    if let Some(mut chunk_idx) = chunk
                        && (chunk_idx > 0 || redraw)
                    {
                        SCROLLBACK.with(|sb| {
                            let sb = sb.borrow();
                            let mut i = 0;
                            while i > scroll {
                                let Some(prev) = sb.prev_line_start(chunk_idx) else {
                                    break;
                                };
                                chunk_idx = prev;
                                last = match last {
                                    None => sb.last_line_start(),
                                    Some(l) => sb.prev_line_start(l),
                                };
                                i -= 1;
                            }
                        });
                        chunk = Some(chunk_idx);
                        if scroll == -1 && !redraw {
                            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_ins_lines(
                                host::message_grid(),
                                0,
                                1,
                                rows,
                                0,
                                host::columns_val(),
                            );
                            pager_clear(0, 1);
                            display_scroll_line(0, chunk_idx);
                        } else {
                            pager_clear(0, rows);
                            let mut row = 0;
                            while let Some(idx) = chunk
                                && row < rows - 1
                            {
                                chunk = display_scroll_line(row, idx);
                                reovim_base::editor_globals::adjust_msg_scrolled(1);
                                row += 1;
                            }
                            redraw = false;
                        }
                        scroll = 0;
                    }
                } else {
                    if reovim_base::editor_globals::cmdline_row() >= rows
                        && !host::ui_ext_messages()
                    {
                        scroll_up(true, false);
                        reovim_base::editor_globals::adjust_msg_scrolled(1);
                    }
                    while scroll > 0
                        && let Some(last_idx) = last
                    {
                        if throttle() && !host::message_grid_ref().is_some_and(|g| g.throttled) {
                            reovim_base::editor_globals::set_msg_scrolled_at_flush(
                                reovim_base::editor_globals::msg_scrolled_at_flush() - 1,
                            );
                            reovim_base::editor_globals::set_msg_grid_scroll_discount(
                                reovim_base::editor_globals::msg_grid_scroll_discount() + 1,
                            );
                        }
                        scroll_up(true, false);
                        increment_scrolled();
                        pager_clear(rows - 2, rows - 1);
                        last = display_scroll_line(rows - 2, last_idx);
                        scroll -= 1;
                    }
                }
                if scroll <= 0 {
                    pager_clear(rows - 1, rows);
                    more_message(false);
                    continue;
                }
                reovim_base::editor_globals::set_lines_left(scroll);
            }
            break;
        }
    }
    let rows = host::rows_val();
    pager_clear(rows - 1, rows);
    reovim_base::editor_globals::set_redraw_cmdline(true);
    reovim_base::editor_globals::set_clear_cmdline(false);
    reovim_base::editor_globals::set_mode_displayed(false);
    host::set_state(old_state);
    host::set_mouse();
    if reovim_base::editor_globals::quit_more() {
        reovim_base::editor_globals::set_msg_row(rows - 1);
        reovim_base::editor_globals::set_msg_col(0);
    }
    host::pager_entered().store(false, core::sync::atomic::Ordering::Relaxed);
    result
}
export!(safe reovim_do_more_prompt,(typed:i32)->bool, {more_prompt(typed)});
export!(safe reovim_msg_moremsg,(full:bool)->(), {more_message(full)});

fn start() {
    let mut returned = false;
    reovim_base::editor_globals::set_msg_row(
        reovim_base::editor_globals::msg_row().max(reovim_base::editor_globals::cmdline_row()),
    );
    if reovim_base::editor_globals::msg_silent() == 0 {
        clear_keep_msg_text();
        reovim_base::editor_globals::set_need_fileinfo(false);
    }
    if reovim_base::editor_globals::need_highlight_changed() {
        // SAFETY: Main-thread highlight-group change notification upcall.
        unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_hg_changed() };
    }
    if reovim_base::editor_globals::need_clr_eos()
        || (host::command_height_val() == 0 && reovim_base::editor_globals::redrawing_cmdline())
    {
        reovim_base::editor_globals::set_need_clr_eos(false);
        if reovim_base::editor_globals::msg_silent() == 0 {
            clear_eos();
        }
    }
    if host::command_height_val() == 0
        && !host::ui_ext_messages()
        && reovim_base::editor_globals::msg_scrolled() == 0
    {
        validate_grid();
        scroll_up(false, true);
        reovim_base::editor_globals::adjust_msg_scrolled(1);
        reovim_base::editor_globals::set_cmdline_row(host::rows_val() - 1);
    }
    if reovim_base::editor_globals::msg_scroll() == 0 && reovim_base::editor_globals::full_screen()
    {
        reovim_base::editor_globals::set_msg_row(reovim_base::editor_globals::cmdline_row());
        reovim_base::editor_globals::set_msg_col(0);
    } else if (reovim_base::editor_globals::msg_didout() || host::command_height_val() == 0)
        && !host::ui_ext_messages()
    {
        if host::command_height_val() == 0
            && !reovim_base::editor_globals::msg_didout()
            && use_printf()
        {
            display_bytes(b"\n", 0, false);
        } else {
            put_character(10, 0);
        }
        returned = true;
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
    }
    if !reovim_base::editor_globals::msg_didany() || reovim_base::editor_globals::lines_left() < 0 {
        reovim_base::editor_globals::set_lines_left(reovim_base::editor_globals::cmdline_row());
        reovim_base::editor_globals::set_msg_didany(false);
    }
    if reovim_base::editor_globals::msg_silent() == 0 {
        reovim_base::editor_globals::set_msg_didout(false);
    }
    if host::ui_ext_messages() {
        flush_external();
    }
    if !returned {
        redirect_bytes(b"\n");
    }
}
/// Pure Safe Rust predicate for whether `msg_end` should invoke `wait_return(0)`.
#[inline]
fn should_wait_return_on_end(
    exiting: bool,
    wait_return: bool,
    state: i32,
    command_mode: i32,
) -> bool {
    !exiting && wait_return && (state & command_mode) == 0
}

fn end() -> bool {
    if should_wait_return_on_end(
        reovim_base::editor_globals::exiting(),
        host::wait_return_val(),
        host::state_val(),
        host::command_mode(),
    ) {
        wait_return(0);
        return false;
    }
    flush_external();
    true
}
/// Pure Safe Rust message delay resolution (`None` when ext_messages suppresses delay;
/// clamped to `100ms` under test mode).
#[inline]
fn resolve_message_delay_ms(milliseconds: u64, testing: bool, ext_messages: bool) -> Option<u64> {
    if ext_messages {
        None
    } else if testing {
        Some(100)
    } else {
        Some(milliseconds)
    }
}

fn delay(milliseconds: u64, ignore: bool) {
    let Some(ms) = resolve_message_delay_ms(
        milliseconds,
        reovim_base::editor_globals::nvim_testing(),
        host::ui_ext_messages(),
    ) else {
        return;
    };
    retired::reovim_message_delay_log(ms);
    host::ui_flush();
    // SAFETY: Main-thread OS sleep delay upcall.
    unsafe {
        retired::os_delay(ms, ignore);
    }
}
export!(safe reovim_msg_start,()->(), {start()});
export!(safe reovim_msg_end,()->bool, {end()});
export!(safe reovim_msg_end_prompt,()->(), {host::set_wait_return(false);reovim_base::editor_globals::set_emsg_on_display(false);reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());reovim_base::editor_globals::set_msg_col(0);if reovim_base::editor_globals::msg_silent()==0 {clear_eos();}reovim_base::editor_globals::set_lines_left(-1);});
fn is_messaging() -> bool {
    let lazyredraw = reovim_base::option_values::LAZYREDRAW.get();
    let key_typed = reovim_base::editor_globals::key_typed();
    let lazy_suppressed = if lazyredraw && !key_typed {
        // SAFETY: Queries main-thread input buffer availability when 'lazyredraw' is set.
        unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_buf_char_avail() }
    } else {
        false
    };
    !lazy_suppressed && (host::command_height_val() > 0 || host::ui_ext_messages())
}
export!(safe reovim_messaging, () -> bool, { is_messaging() });
export!(safe reovim_msg_delay,(milliseconds:u64,ignore:bool)->(), {delay(milliseconds,ignore)});
export!(safe reovim_msg_check_for_delay,(scroll:bool)->(), {if (reovim_base::editor_globals::emsg_on_display() || (scroll && reovim_base::editor_globals::msg_scroll()!=0)) && !reovim_base::editor_globals::did_wait_return() && reovim_base::editor_globals::emsg_silent()==0 && !reovim_base::editor_globals::in_assert_fails() && !host::ui_ext_messages() {delay(1006,true);reovim_base::editor_globals::set_emsg_on_display(false);if scroll {reovim_base::editor_globals::set_msg_scroll(0);}}});

fn screen_size_bytes(bytes: &[u8]) -> i32 {
    let mut offset = 0usize;
    let mut width = 0i32;
    while offset < bytes.len() && bytes[offset] != 0 {
        let rest = &bytes[offset..];
        width = width.wrapping_add(pointer_cells_slice(rest));
        offset += (cluster_slice(rest, false) as usize).max(1);
    }
    width
}

#[inline]
fn screen_size_cstr(text: &core::ffi::CStr) -> i32 {
    screen_size_bytes(text.to_bytes())
}

fn pointer_cells_slice(bytes: &[u8]) -> i32 {
    let first = bytes.first().copied().unwrap_or(0);
    if first >= 128 {
        unicode_cells_slice(bytes)
    } else {
        i32::from(host::chartab_byte(first) & 7)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TruncatePlan {
    Empty,
    Whole,
    Ellipsis {
        prefix_end: usize,
        tail_start: usize,
    },
    ClipOnly,
}

fn compute_truncate_plan(
    text: &[u8],
    room_in: i32,
    capacity: usize,
    cells_at: impl Fn(&[u8]) -> i32,
    cluster_len: impl Fn(&[u8]) -> i32,
    head_off: impl Fn(&[u8], usize) -> i32,
) -> TruncatePlan {
    if text.is_empty() {
        return TruncatePlan::Empty;
    }
    let room = if room_in < 3 { 0 } else { room_in - 3 };
    let half = room / 2;
    let mut length = 0i32;
    let mut end = 0usize;
    while length < half && end < capacity {
        if end >= text.len() {
            return TruncatePlan::Whole;
        }
        let cells = cells_at(&text[end..]);
        if length + cells > half {
            break;
        }
        length += cells;
        let current = text[end];
        let next = text.get(end + 1).copied().unwrap_or(0);
        let mut n = if (32..127).contains(&current) && next < 128 {
            1
        } else {
            cluster_len(&text[end..])
        };
        while n > 1 {
            n -= 1;
            end += 1;
            if end == capacity {
                break;
            }
        }
        end += 1;
    }
    let mut back = text.len() as i32;
    let mut tail = back;
    loop {
        back = back - head_off(text, (back - 1) as usize) - 1;
        let cells = cells_at(&text[back as usize..]);
        if length + cells > room || back == 0 {
            break;
        }
        length += cells;
        tail = back;
    }
    if (tail as usize) <= end + 3 {
        TruncatePlan::Whole
    } else if end + 3 < capacity {
        TruncatePlan::Ellipsis {
            prefix_end: end,
            tail_start: tail as usize,
        }
    } else {
        TruncatePlan::ClipOnly
    }
}

fn apply_truncate_into(text: &[u8], output: &mut [u8], plan: TruncatePlan) {
    if output.is_empty() {
        return;
    }
    let cap = output.len();
    match plan {
        TruncatePlan::Empty => {
            output[0] = 0;
        }
        TruncatePlan::Whole => {
            let n = text.len().min(cap - 1);
            output[..n].copy_from_slice(&text[..n]);
            output[n] = 0;
        }
        TruncatePlan::Ellipsis {
            prefix_end,
            tail_start,
        } => {
            output[..prefix_end].copy_from_slice(&text[..prefix_end]);
            output[prefix_end..prefix_end + 3].copy_from_slice(b"...");
            let tail = &text[tail_start..];
            let max_tail = (cap - prefix_end - 3).saturating_sub(1);
            let n = tail.len().min(max_tail);
            output[prefix_end + 3..prefix_end + 3 + n].copy_from_slice(&tail[..n]);
            output[prefix_end + 3 + n] = 0;
        }
        TruncatePlan::ClipOnly => {
            output[cap - 1] = 0;
        }
    }
}

fn apply_truncate_in_place(buf: &mut [u8], text_len: usize, plan: TruncatePlan) {
    if buf.is_empty() {
        return;
    }
    let cap = buf.len();
    match plan {
        TruncatePlan::Empty => {
            buf[0] = 0;
        }
        TruncatePlan::Whole => {
            let n = text_len.min(cap - 1);
            buf[n] = 0;
        }
        TruncatePlan::Ellipsis {
            prefix_end,
            tail_start,
        } => {
            let tail_len = text_len.saturating_sub(tail_start);
            let max_tail = (cap - prefix_end - 3).saturating_sub(1);
            let n = tail_len.min(max_tail);
            buf.copy_within(tail_start..tail_start + n, prefix_end + 3);
            buf[prefix_end..prefix_end + 3].copy_from_slice(b"...");
            buf[prefix_end + 3 + n] = 0;
        }
        TruncatePlan::ClipOnly => {
            buf[cap - 1] = 0;
        }
    }
}

fn truncate_into_slice(text: &[u8], out: &mut [u8], room_in: i32) {
    if out.is_empty() {
        return;
    }
    let plan = compute_truncate_plan(
        text,
        room_in,
        out.len(),
        pointer_cells_slice,
        |s| cluster_slice(s, false),
        |base, idx| crate::value::mbyte::utf_head_off_slice(base, idx) as i32,
    );
    apply_truncate_into(text, out, plan);
}

fn truncate_in_place_slice(buf: &mut [u8], text_len: usize, room_in: i32) {
    if buf.is_empty() {
        return;
    }
    let text_len = text_len.min(buf.len());
    let plan = compute_truncate_plan(
        &buf[..text_len],
        room_in,
        buf.len(),
        pointer_cells_slice,
        |s| cluster_slice(s, false),
        |base, idx| crate::value::mbyte::utf_head_off_slice(base, idx) as i32,
    );
    apply_truncate_in_place(buf, text_len, plan);
}

fn should_truncate_room(text: &core::ffi::CStr, force: bool) -> Option<i32> {
    if (reovim_base::editor_globals::msg_scroll() == 0
        && !host::wait_return_val()
        && host::shortmess(retired::TRUNCATE_FLAGS[0])
        && !reovim_base::editor_globals::exmode_active()
        && reovim_base::editor_globals::msg_silent() == 0
        && !host::ui_ext_messages())
        || force
    {
        let len = screen_size_cstr(text);
        let room = if reovim_base::editor_globals::msg_scrolled() != 0 {
            (host::rows_val() - reovim_base::editor_globals::msg_row()) * host::columns_val() - 1
        } else {
            (host::rows_val() - reovim_base::editor_globals::msg_row() - 1) * host::columns_val()
                + reovim_base::editor_globals::sc_col()
                - 1
        };
        if len > room && room > 0 {
            return Some(room);
        }
    }
    None
}

fn string_truncate_vec(text: &core::ffi::CStr, force: bool) -> Option<Vec<u8>> {
    let room = should_truncate_room(text, force)?;
    let cap = ((room + 2) * 18) as usize;
    let text_bytes = text.to_bytes();
    let mut out = vec![0u8; cap];
    let plan = compute_truncate_plan(
        text_bytes,
        room,
        cap,
        pointer_cells_slice,
        |s| cluster_slice(s, false),
        |base, idx| crate::value::mbyte::utf_head_off_slice(base, idx) as i32,
    );
    apply_truncate_into(text_bytes, &mut out, plan);
    Some(out)
}
/// Computes the leading truncation offset in `buf` when `total_cells > room`,
/// writes `b'<'` at that offset, and returns the offset.
fn truncate_prefix_offset(
    buf: &mut [u8],
    room: i32,
    mut size: i32,
    cells_at: impl Fn(&[u8]) -> i32,
    cluster_at: impl Fn(&[u8]) -> usize,
) -> usize {
    if size <= room || buf.is_empty() {
        return 0;
    }
    let mut n = 0usize;
    while size >= room && n < buf.len() {
        size -= cells_at(&buf[n..]);
        n += cluster_at(&buf[n..]).max(1);
    }
    let offset = n.saturating_sub(1).min(buf.len() - 1);
    buf[offset] = b'<';
    offset
}

/// Pure Safe Rust in-place message truncation: writes `'<'` at the returned byte offset
/// within `buf` (excluding any trailing NUL) when the message exceeds available command-line room.
fn may_truncate_bytes(force: bool, buf: &mut [u8]) -> usize {
    if host::ui_ext_messages() {
        return 0;
    }
    let room = (host::rows_val() - reovim_base::editor_globals::cmdline_row() - 1)
        * host::columns_val()
        + reovim_base::editor_globals::sc_col()
        - 1;
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    if room > 0
        && (force
            || (host::shortmess(retired::TRUNCATE_FLAGS[1])
                && !reovim_base::editor_globals::exmode_active()))
        && len as i32 - room > 0
    {
        let size = screen_size_bytes(&buf[..len]);
        if size <= room {
            return 0;
        }
        return truncate_prefix_offset(&mut buf[..len], room, size, unicode_cells_slice, |s| {
            cluster_slice(s, false) as usize
        });
    }
    0
}

/// Safe Rust `msg_trunc`: records `buf` in message history, truncates in place if needed,
/// displays it, and returns the displayed `CStr` slice on success.
pub fn msg_trunc_buf(buf: &mut [u8], force: bool, highlight: i32) -> Option<&core::ffi::CStr> {
    let text_len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    add_history_bytes(&buf[..text_len], highlight);
    let offset = may_truncate_bytes(force, &mut buf[..text_len]);
    let cstr = core::ffi::CStr::from_bytes_until_nul(&buf[offset..]).unwrap_or(c"");
    reovim_base::editor_globals::set_msg_hist_off(true);
    let ok = message_cstr(cstr, highlight, false, false);
    reovim_base::editor_globals::set_msg_hist_off(false);
    ok.then_some(cstr)
}

fn multiline_bytes(bytes: &[u8], highlight: i32, interrupt: bool, history: bool, clear: &mut bool) {
    let mut chunk_start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if interrupt && reovim_base::editor_globals::got_int() {
            return;
        }
        if matches!(b, b'\n' | b'\t' | b'\r' | 7) {
            outtrans_part(&bytes[chunk_start..i], highlight, history, false);
            if b != b'\t' && *clear {
                if reovim_base::editor_globals::msg_silent() == 0 {
                    clear_eos();
                }
                *clear = false;
            }
            if b == 7 {
                host::beep(host::shell_bell());
            } else {
                put_character(i32::from(b), highlight);
            }
            chunk_start = i + 1;
        }
    }
    if chunk_start == 0 || chunk_start < bytes.len() {
        outtrans_bytes(&bytes[chunk_start..], highlight, history);
    }
}

fn message_cstr(text: &core::ffi::CStr, highlight: i32, keep: bool, multiple: bool) -> bool {
    if keep && multiple {
        std::process::abort();
    }
    if !reovim_base::editor_globals::emsg_on_display() && filtered_cstr(text) {
        return true;
    }
    if highlight == 0 {
        host::v_set_cstr(retired::VV_STATUSMSG, text);
    }
    if host::message_entered().load(core::sync::atomic::Ordering::Relaxed) >= 3 {
        return true;
    }
    host::message_entered().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    if host::multihl().load(core::sync::atomic::Ordering::Relaxed) == 0 {
        let bytes = text.to_bytes();
        let changed = !is_keep_msg(text)
            || (bytes.first() != Some(&b'<')
                && HISTORY.with(|h| {
                    h.borrow()
                        .last_first_chunk_equals(bytes)
                        .is_some_and(|eq| !eq)
                }));
        if changed {
            add_history_bytes(bytes, highlight);
        }
    }
    if host::multihl().load(core::sync::atomic::Ordering::Relaxed) == 0 {
        start();
    }
    let truncated_buf = string_truncate_vec(text, false);
    let active: &core::ffi::CStr = truncated_buf
        .as_deref()
        .and_then(|b| core::ffi::CStr::from_bytes_until_nul(b).ok())
        .unwrap_or(text);
    let mut clear = true;
    if multiple {
        multiline_bytes(active.to_bytes(), highlight, false, false, &mut clear);
    } else {
        outtrans_bytes(active.to_bytes(), highlight, false);
    }
    if clear && reovim_base::editor_globals::msg_silent() == 0 {
        clear_eos();
    }
    let result = if host::multihl().load(core::sync::atomic::Ordering::Relaxed) == 0 {
        end()
    } else {
        true
    };
    if keep
        && result
        && screen_size_cstr(active)
            < (host::rows_val() - reovim_base::editor_globals::cmdline_row() - 1)
                * host::columns_val()
                + reovim_base::editor_globals::sc_col()
    {
        keep_message_bytes(Some(active.to_bytes()), 0);
    }
    reovim_base::editor_globals::set_need_fileinfo(false);
    host::message_entered().fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
    result
}
export!(reovim_trunc_string,(text:*const u8,output:*mut u8,room:i32,capacity:i32)->(), {
    if capacity <= 0 {
        return;
    }
    let cap = capacity as usize;
    let text_len = crate::garray::string_len(text);
    if text == output.cast_const() {
        if text_len <= cap {
            let buf = core::slice::from_raw_parts_mut(output, cap);
            truncate_in_place_slice(buf, text_len, room);
        } else {
            let text_slice = core::slice::from_raw_parts(text, text_len);
            let plan = compute_truncate_plan(
                text_slice,
                room,
                cap,
                pointer_cells_slice,
                |s| cluster_slice(s, false),
                |base, idx| crate::value::mbyte::utf_head_off_slice(base, idx) as i32,
            );
            let buf = core::slice::from_raw_parts_mut(output, cap);
            apply_truncate_in_place(buf, text_len, plan);
        }
    } else {
        let text_slice = core::slice::from_raw_parts(text, text_len);
        let out = core::slice::from_raw_parts_mut(output, cap);
        truncate_into_slice(text_slice, out, room);
    }
});
export!(reovim_msg_strtrunc,(text:*const u8,force:i32)->*mut u8, {
    let cstr = core::ffi::CStr::from_ptr(text.cast());
    if let Some(buf) = string_truncate_vec(cstr, force != 0) {
        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        alloc_c_cstr(&buf[..len])
    } else {
        ptr::null_mut()
    }
});
export!(reovim_msg_may_trunc,(force:bool,text:*mut u8)->*mut u8, {let len=crate::garray::string_len(text);let buf=core::slice::from_raw_parts_mut(text,len);text.add(may_truncate_bytes(force,buf))});
export!(reovim_msg_multiline,(text:ApiString,highlight:i32,interrupt:bool,history:bool,clear:*mut bool)->(), {
    let bytes = if text.data.is_null() || text.size == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(text.data, text.size)
    };
    multiline_bytes(bytes, highlight, interrupt, history, &mut *clear);
});
export!(reovim_msg_keep,(text:*const u8,highlight:i32,keep:bool,multiple:bool)->bool, {
    message_cstr(core::ffi::CStr::from_ptr(text.cast()), highlight, keep, multiple)
});
export!(reovim_msg,(text:*const u8,highlight:i32)->bool, {
    message_cstr(core::ffi::CStr::from_ptr(text.cast()), highlight, false, false)
});

/// Emits a message from a NUL-terminated `CStr` safely on the editor main thread.
#[inline]
pub fn msg_cstr(text: &core::ffi::CStr, highlight: i32) -> bool {
    message_cstr(text, highlight, false, false)
}

/// Emits an error message (`emsg`) from a NUL-terminated `CStr` safely on the editor main thread.
#[inline]
pub fn emsg_cstr(text: &core::ffi::CStr) -> bool {
    error_cstr(text, Some(c"emsg"), host::error_highlight(), false)
}
export!(reovim_verb_msg,(text:*const u8)->i32, {verbose_enter();let result=message_cstr(core::ffi::CStr::from_ptr(text.cast()),0,false,false);verbose_leave();i32::from(result)});
export!(reovim_msg_trunc,(text:*mut u8,force:bool,highlight:i32)->*mut u8, {let len=crate::garray::string_len(text);let buf=core::slice::from_raw_parts_mut(text,len+1);msg_trunc_buf(buf,force,highlight).map_or(ptr::null_mut(),|s| s.as_ptr().cast_mut().cast())});

fn reset_source() {
    SOURCE_TRACKER.with(|s| s.borrow_mut().reset());
}
fn hit_return(newline: bool) {
    let saved = reovim_base::option_values::MORE.get();
    if !newline {
        reovim_base::option_values::MORE.set(false);
    }
    if reovim_base::editor_globals::msg_didout() {
        put_character(10, 0);
    }
    reovim_base::option_values::MORE.set(false);
    if reovim_base::editor_globals::got_int() {
        puts_bytes(b"Interrupt: ", 0, false);
    }
    puts_bytes(
        b"Press ENTER or type command to continue",
        retired::HLF_R,
        false,
    );
    if !use_printf() && reovim_base::editor_globals::msg_silent() == 0 {
        clear_eos();
    }
    reovim_base::option_values::MORE.set(saved);
}
#[inline]
fn is_wait_return_back_key(code: i32) -> bool {
    matches!(code, 98 | 2 | 107 | 117 | 103)
        || code == retired::PAGER_KEYS[1]
        || code == retired::PAGER_KEYS[3]
}

#[inline]
fn is_wait_return_forward_key(code: i32) -> bool {
    matches!(code, 106 | 100 | 102 | 6)
        || code == retired::PAGER_KEYS[2]
        || code == retired::PAGER_KEYS[4]
}

#[inline]
fn is_wait_return_dismiss_key(code: i32) -> bool {
    matches!(code, 13 | 10 | 32 | 3 | 113)
}

#[inline]
fn is_wait_return_cmdline_key(code: i32) -> bool {
    matches!(code, 58 | 63 | 47)
}

struct WaitReturnInputScope {
    saved_recording: i32,
    saved_scriptout: *mut c_void,
}

impl WaitReturnInputScope {
    fn enter() -> Self {
        host::no_mapping_add(1);
        reovim_base::editor_globals::adjust_allow_keys(1);
        let saved_recording = reovim_base::editor_globals::reg_recording();
        let saved_scriptout = host::scriptout_ptr();
        reovim_base::editor_globals::set_reg_recording(0);
        host::set_scriptout_ptr(ptr::null_mut());
        Self {
            saved_recording,
            saved_scriptout,
        }
    }
}

impl Drop for WaitReturnInputScope {
    fn drop(&mut self) {
        host::no_mapping_add(-1);
        reovim_base::editor_globals::adjust_allow_keys(-1);
        reovim_base::editor_globals::set_reg_recording(self.saved_recording);
        host::set_scriptout_ptr(self.saved_scriptout);
    }
}

fn wait_return(redraw: i32) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if redraw == 1 {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_all_later(retired::REDRAW_KINDS[1]);
        }
        if host::ui_ext_messages() {
            crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
                c"Press any key to continue".as_ptr().cast_mut().cast(),
                retired::HLF_M,
                true,
                ptr::null_mut(),
            );
            return;
        }
        if reovim_base::editor_globals::msg_silent() != 0
            || (reovim_base::editor_globals::headless_mode() && host::ui_count_val() == 0)
        {
            return;
        }
        if reovim_base::editor_globals::vgetc_busy() > 0 {
            return;
        }
        host::set_wait_return(true);
        if reovim_base::editor_globals::no_wait_return() != 0 {
            if !reovim_base::editor_globals::exmode_active() {
                reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
            }
            return;
        }
        reovim_base::editor_globals::set_redir_off(true);
        let old_state = host::state_val();
        let mut code;
        if reovim_base::editor_globals::quit_more() {
            code = 13;
            reovim_base::editor_globals::set_quit_more(false);
            reovim_base::editor_globals::set_got_int(false);
        } else if reovim_base::editor_globals::exmode_active() {
            puts_bytes(b" ", 0, false);
            code = 13;
            reovim_base::editor_globals::set_got_int(false);
        } else if !crate::upcalls_l5_input::reovim_upcall_l5i_buf_stuff_empty() {
            code = 13;
        } else {
            host::set_state(retired::MODE_HITRETURN);
            host::set_mouse();
            reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
            if reovim_base::editor_globals::need_check_timestamps() {
                crate::upcalls_l2::reovim_upcall_l2_check_timestamps(0);
            }
            if host::command_height_val() == 0
                && !host::ui_ext_messages()
                && reovim_base::editor_globals::msg_scrolled() == 0
            {
                validate_grid();
                scroll_up(false, true);
                reovim_base::editor_globals::adjust_msg_scrolled(1);
                reovim_base::editor_globals::set_cmdline_row(host::rows_val() - 1);
            }
            if host::message_flags().load(core::sync::atomic::Ordering::Relaxed)
                & retired::K_OPT_MOPT_FLAG_HIT_ENTER
                != 0
            {
                hit_return(true);
                loop {
                    let interrupted = reovim_base::editor_globals::got_int();
                    {
                        let _scope = WaitReturnInputScope::enter();
                        code = crate::upcalls_l5_input::reovim_upcall_l5i_buf_safe_vgetc();
                        if interrupted && reovim_base::editor_globals::global_busy() == 0 {
                            reovim_base::editor_globals::set_got_int(false);
                        }
                    }
                    if reovim_base::option_values::MORE.get() {
                        let rows = host::rows_val();
                        if is_wait_return_back_key(code) {
                            if reovim_base::editor_globals::msg_scrolled() > rows {
                                more_prompt(code);
                            } else {
                                reovim_base::editor_globals::set_msg_didout(false);
                                code = host::ignored_keys()[0];
                                reovim_base::editor_globals::set_msg_col(0);
                            }
                            if reovim_base::editor_globals::quit_more() {
                                code = 13;
                                reovim_base::editor_globals::set_quit_more(false);
                                reovim_base::editor_globals::set_got_int(false);
                            } else if code != host::ignored_keys()[0] {
                                code = host::ignored_keys()[0];
                                hit_return(false);
                            }
                        } else if reovim_base::editor_globals::msg_scrolled() > rows - 2
                            && is_wait_return_forward_key(code)
                        {
                            code = host::ignored_keys()[0];
                        }
                    }
                    if !((interrupted && code == 3) || host::ignored_keys().contains(&code)) {
                        break;
                    }
                }
                crate::upcalls_l5_input::reovim_upcall_l5i_os_breakcheck();
                if retired::CLICK_KEYS.contains(&code) {
                    host::mouse_position();
                } else if !is_wait_return_dismiss_key(code) {
                    crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_char_typebuf(
                        reovim_base::editor_globals::vgetc_char(),
                        reovim_base::editor_globals::vgetc_mod_mask(),
                        true,
                    );
                    reovim_base::editor_globals::set_do_redraw(true);
                }
            } else {
                code = 13;
                crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_sleep(
                    i64::from(host::message_wait().load(core::sync::atomic::Ordering::Relaxed)),
                    true,
                );
            }
        }
        reovim_base::editor_globals::set_redir_off(false);
        if is_wait_return_cmdline_key(code) {
            if !reovim_base::editor_globals::exmode_active() {
                reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
            }
            reovim_base::editor_globals::set_skip_redraw(true);
            reovim_base::editor_globals::set_do_redraw(false);
        }
        let temporary_state = host::state_val();
        host::set_state(old_state);
        host::set_mouse();
        check();
        host::set_wait_return(false);
        reovim_base::editor_globals::set_did_wait_return(true);
        reovim_base::editor_globals::set_emsg_on_display(false);
        reovim_base::editor_globals::set_lines_left(-1);
        reset_source();
        if KEEP_MSG.with_borrow(|kept| {
            kept.as_deref().is_some_and(|k| {
                screen_size_cstr(k)
                    >= (host::rows_val() - reovim_base::editor_globals::cmdline_row() - 1)
                        * host::columns_val()
                        + reovim_base::editor_globals::sc_col()
            })
        }) {
            clear_keep_msg_text();
        }
        if temporary_state == retired::MODE_SETWSIZE {
            crate::upcalls_l6_ui::reovim_upcall_l6u_refresh();
        } else if !reovim_base::editor_globals::skip_redraw()
            && (redraw == 1 || (reovim_base::editor_globals::msg_scrolled() != 0 && redraw != -1))
        {
            crate::upcalls_l6_screen::reovim_upcall_l6s_redraw_later(
                *crate::value::window::host::current_win(),
                retired::REDRAW_KINDS[0],
            );
        }
    }
}
/// # Safety
/// Editor main-thread ABI entry point for resetting last error-source tracking.
pub unsafe extern "C-unwind" fn reovim_reset_last_sourcing() {
    reset_source();
}
export!(safe reovim_hit_return_msg,(newline:bool)->(), {hit_return(newline)});
export!(safe reovim_wait_return,(redraw:i32)->(), {wait_return(redraw)});

#[derive(Debug, Clone, PartialEq, Eq)]
struct SourceLocation {
    /// NUL-terminated source name bytes, if present.
    name: Option<Vec<u8>>,
    line: i32,
}

impl SourceLocation {
    #[inline]
    fn name_bytes(&self) -> Option<&[u8]> {
        self.name
            .as_deref()
            .map(|v| &v[..v.len().saturating_sub(1)])
    }

    #[inline]
    fn name_ptr(&self) -> *const u8 {
        self.name.as_deref().map_or(ptr::null(), <[u8]>::as_ptr)
    }
}

fn current_source_location() -> Option<SourceLocation> {
    // SAFETY: `host::source_stack()` is a main-thread `GArray` of `SourceFrame` entries.
    unsafe {
        let stack = &*host::source_stack();
        if stack.data.is_null() || stack.len <= 0 {
            return None;
        }
        let frame = &*stack
            .data
            .cast::<SourceFrame>()
            .add((stack.len - 1) as usize);
        let name = (!frame.name.is_null()).then(|| {
            let bytes = core::ffi::CStr::from_ptr(frame.name.cast()).to_bytes();
            let mut owned = Vec::with_capacity(bytes.len() + 1);
            owned.extend_from_slice(bytes);
            owned.push(0);
            owned
        });
        Some(SourceLocation {
            name,
            line: frame.line,
        })
    }
}
fn other_source() -> bool {
    let Some(loc) = current_source_location() else {
        return false;
    };
    let Some(bytes) = loc.name_bytes() else {
        return false;
    };
    SOURCE_TRACKER.with(|s| s.borrow().is_different_name(bytes))
}
fn error_source_bytes() -> Option<Vec<u8>> {
    let loc = current_source_location()?;
    let fallback = loc.name_bytes()?;
    if !other_source() {
        return None;
    }
    // SAFETY: `retired::estack_sfile(0)` returns null or an owned NUL-terminated C string to free.
    let name_owned = unsafe {
        let owned = retired::estack_sfile(0);
        if owned.is_null() {
            None
        } else {
            let bytes = core::ffi::CStr::from_ptr(owned.cast()).to_bytes().to_vec();
            reovim_base::allocation::ops::free(owned.cast());
            Some(bytes)
        }
    };
    let name_bytes = name_owned.as_deref().unwrap_or(fallback);
    let capacity = name_bytes.len() + b"Error in :".len() + 1;
    let mut out = vec![0u8; capacity];
    let len = format_error_in_name(name_bytes, &mut out);
    out.truncate(len + 1);
    Some(out)
}
fn error_line_bytes() -> Option<Vec<u8>> {
    let loc = current_source_location()?;
    let bytes = loc.name_bytes()?;
    if SOURCE_TRACKER.with(|s| s.borrow().needs_line(bytes, loc.line)) {
        let mut out = vec![0u8; 32];
        let len = format_error_line_num(loc.line, &mut out);
        out.truncate(len + 1);
        return Some(out);
    }
    None
}
fn source(highlight: i32) {
    if host::source_recursive().load(core::sync::atomic::Ordering::Relaxed) {
        return;
    }
    host::source_recursive().store(true, core::sync::atomic::Ordering::Relaxed);
    reovim_base::editor_globals::adjust_no_wait_return(1);
    if let Some(text) = error_source_bytes() {
        reovim_base::editor_globals::set_msg_scroll(1);
        let cstr = core::ffi::CStr::from_bytes_until_nul(&text).unwrap_or(c"");
        message_cstr(cstr, highlight, false, false);
    }
    if let Some(text) = error_line_bytes() {
        let cstr = core::ffi::CStr::from_bytes_until_nul(&text).unwrap_or(c"");
        message_cstr(cstr, retired::HLF_N, false, false);
        if let Some(loc) = current_source_location() {
            SOURCE_TRACKER.with(|s| s.borrow_mut().set_line(loc.line));
        }
    }
    let loc = current_source_location();
    let name = loc.as_ref().and_then(SourceLocation::name_bytes);
    if name.is_none() || other_source() {
        match name {
            None => SOURCE_TRACKER.with(|s| s.borrow_mut().set_name(None)),
            Some(bytes) => {
                SOURCE_TRACKER.with(|s| s.borrow_mut().set_name(Some(bytes)));
                if !redirecting() {
                    put_character(10, highlight);
                }
            }
        }
    }
    reovim_base::editor_globals::adjust_no_wait_return(-1);
    host::source_recursive().store(false, core::sync::atomic::Ordering::Relaxed);
}
export!(safe reovim_msg_source,(highlight:i32)->(), {source(highlight)});

fn error_not_now() -> bool {
    (reovim_base::editor_globals::emsg_off() > 0
        && !host::debug_option_contains(b'm')
        && !host::debug_option_contains(b't'))
        || reovim_base::editor_globals::emsg_skip() > 0
}
fn redirect_silent_error(text: &[u8]) {
    if !reovim_base::editor_globals::emsg_noredir() {
        start();
        for mut buf in [error_source_bytes(), error_line_bytes()]
            .into_iter()
            .flatten()
        {
            if let Some(last) = buf.last_mut() {
                *last = b'\n';
            }
            redirect_bytes(&buf);
        }
        redirect_bytes(text);
    }
}

fn error_cstr(
    text: &core::ffi::CStr,
    kind: Option<&core::ffi::CStr>,
    highlight: i32,
    multiple: bool,
) -> bool {
    if error_not_now() {
        return true;
    }
    reovim_base::editor_globals::add_called_emsg(1);
    let severe = reovim_base::editor_globals::emsg_severe() != 0;
    reovim_base::editor_globals::set_emsg_severe(0);
    // SAFETY: Main-thread message subsystem state, source frame, and error upcalls uphold Neovim invariants.
    unsafe {
        if reovim_base::editor_globals::emsg_off() == 0 || host::debug_option_contains(b't') {
            let mut ignore = false;
            if crate::upcalls_l4_eval::reovim_upcall_l4e_cause_errthrow(
                text.as_ptr().cast(),
                multiple,
                host::multihl().load(core::sync::atomic::Ordering::Relaxed) > 1,
                severe,
                &raw mut ignore,
            ) {
                if !ignore {
                    reovim_base::editor_globals::adjust_did_emsg(1);
                }
                return true;
            }
            if reovim_base::editor_globals::in_assert_fails()
                && !reovim_base::editor_globals::EMSG_ASSERT_FAILS_MSG.is_set()
            {
                reovim_base::editor_globals::EMSG_ASSERT_FAILS_MSG.replace(Some(text.to_owned()));
                let loc = current_source_location();
                reovim_base::editor_globals::set_emsg_assert_fails_lnum(i64::from(
                    loc.as_ref().map_or(0, |l| l.line),
                ));
                let name_bytes = loc
                    .as_ref()
                    .and_then(SourceLocation::name_bytes)
                    .unwrap_or(b"");
                let name_end = name_bytes
                    .iter()
                    .position(|&b| b == 0)
                    .unwrap_or(name_bytes.len());
                reovim_base::editor_globals::EMSG_ASSERT_FAILS_CONTEXT
                    .replace(std::ffi::CString::new(&name_bytes[..name_end]).ok());
            }
            host::v_set_cstr(retired::VV_ERRMSG, text);
            if reovim_base::editor_globals::emsg_silent() != 0 {
                redirect_silent_error(text.to_bytes());
                let loc = current_source_location();
                retired::reovim_message_error_log(
                    true,
                    text.as_ptr().cast(),
                    loc.as_ref().map_or(ptr::null(), SourceLocation::name_ptr),
                    loc.as_ref().map_or(0, |l| l.line),
                );
                return true;
            }
            let loc = current_source_location();
            retired::reovim_message_error_log(
                false,
                text.as_ptr().cast(),
                loc.as_ref().map_or(ptr::null(), SourceLocation::name_ptr),
                loc.as_ref().map_or(0, |l| l.line),
            );
            reovim_base::editor_globals::set_ex_exitval(1);
            reovim_base::editor_globals::set_msg_silent(0);
            reovim_base::editor_globals::set_cmd_silent(false);
            if reovim_base::editor_globals::global_busy() != 0 {
                reovim_base::editor_globals::set_global_busy(
                    reovim_base::editor_globals::global_busy() + 1,
                );
            }
            if reovim_base::option_values::ERRORBELLS.get() {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_beep_flush();
            } else {
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_flush_buffers(
                    retired::FLUSH_MINIMAL,
                );
            }
            reovim_base::editor_globals::adjust_did_emsg(1);
        }
    }
    reovim_base::editor_globals::set_emsg_on_display(true);
    if reovim_base::editor_globals::msg_scrolled() != 0 {
        host::set_wait_return(true);
    }
    set_kind(kind.map_or(ptr::null(), |k| k.as_ptr().cast()));
    reovim_base::editor_globals::set_msg_scroll(1);
    let saved = reovim_base::editor_globals::msg_ext_skip_flush();
    reovim_base::editor_globals::set_msg_ext_skip_flush(true);
    source(highlight);
    reovim_base::editor_globals::set_msg_nowait(false);
    let result = message_cstr(text, highlight, false, multiple);
    reovim_base::editor_globals::set_msg_ext_skip_flush(saved);
    result
}

fn internal_message_cstr(text: &core::ffi::CStr) {
    if error_not_now() {
        return;
    }
    error_cstr(text, Some(c"emsg"), host::error_highlight(), false);
    if retired::ABORT_INTERNAL {
        host::v_set_cstr(retired::VV_ERRMSG, text);
        put_character(10, 0);
        host::ui_flush();
        std::process::abort();
    }
}
pub extern "C-unwind" fn reovim_emsg_not_now() -> i32 {
    i32::from(error_not_now())
}
export!(reovim_emsg_multiline,(text:*const u8,kind:*const u8,highlight:i32,multiple:bool)->bool, {
    let text_cstr = core::ffi::CStr::from_ptr(text.cast());
    let kind_cstr = (!kind.is_null()).then(|| core::ffi::CStr::from_ptr(kind.cast()));
    error_cstr(text_cstr, kind_cstr, highlight, multiple)
});
export!(reovim_emsg,(text:*const u8)->bool, {
    error_cstr(core::ffi::CStr::from_ptr(text.cast()), Some(c"emsg"), host::error_highlight(), false)
});
export!(reovim_iemsg,(text:*const u8)->(), {
    internal_message_cstr(core::ffi::CStr::from_ptr(text.cast()));
});

/// Emits an internal error message (`iemsg`) from a NUL-terminated `CStr` safely on the editor main thread.
#[inline]
pub fn iemsg_cstr(text: &core::ffi::CStr) {
    internal_message_cstr(text);
}
export!(reovim_msg_semsg_event,(args:*mut *mut c_void)->(), {
    let text = (*args).cast::<u8>();
    error_cstr(core::ffi::CStr::from_ptr(text.cast()), Some(c"emsg"), host::error_highlight(), false);
    reovim_base::allocation::ops::free(text.cast());
});
export!(reovim_msg_semsg_multiline_event,(args:*mut *mut c_void)->(), {
    let text = (*args).cast::<u8>();
    error_cstr(core::ffi::CStr::from_ptr(text.cast()), Some(c"emsg"), host::error_highlight(), true);
    reovim_base::allocation::ops::free(text.cast());
});

/// Whether `:filter` keeps the message `text` from being shown.
pub fn filtered_cstr(text: &core::ffi::CStr) -> bool {
    // SAFETY: Main-thread filter regex match state and NUL-terminated `text` uphold Neovim invariants.
    unsafe {
        if (*host::filter_match()).prog.is_null() {
            return false;
        }
        let matched = crate::upcalls_l3::reovim_upcall_l3_vim_regexec_string(
            host::filter_match(),
            text.as_ptr().cast(),
            0,
            false,
        );
        if host::filter_force_val() {
            matched
        } else {
            !matched
        }
    }
}
/// Pure Safe Rust formatter for `v:scrollstart` (`"Unknown"` or `"<source> line <lnum>"`).
fn format_scrollstart(source_name: Option<&[u8]>, line: i32) -> Vec<u8> {
    let Some(name) = source_name else {
        return b"Unknown\0".to_vec();
    };
    let mut out = Vec::with_capacity(name.len() + 24);
    out.extend_from_slice(name);
    out.extend_from_slice(b" line ");
    let mut num_buf = [0u8; 20];
    let start = format_i32_cstr(line, &mut num_buf);
    out.extend_from_slice(&num_buf[start..19]);
    out.push(0);
    out
}

fn increment_scrolled() {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if *crate::upcalls_l4_eval::reovim_upcall_l4e_v_get_str(retired::VV_SCROLLSTART) == 0 {
            let loc = current_source_location();
            let formatted = format_scrollstart(
                loc.as_ref().and_then(SourceLocation::name_bytes),
                loc.as_ref().map_or(0, |l| l.line),
            );
            let cstr = core::ffi::CStr::from_bytes_until_nul(&formatted).unwrap_or(c"Unknown");
            host::v_set_cstr(retired::VV_SCROLLSTART, cstr);
        }
        reovim_base::editor_globals::adjust_msg_scrolled(1);
        crate::upcalls_l6_screen::reovim_upcall_l6s_set_must_redraw(retired::REDRAW_KINDS[0]);
    }
}
export!(reovim_message_filtered,(text:*const u8)->bool, {
    filtered_cstr(core::ffi::CStr::from_ptr(text.cast()))
});
export!(safe reovim_inc_msg_scrolled,()->(), {increment_scrolled()});

/// Pure Safe Rust formatter building the prefix chunks (`title`, `": "`, `percent% `)
/// for a progress notification message. Returns an empty `Vec` if neither `title` nor
/// a positive `percent` is present.
fn format_progress_prefix_chunks(
    title: Option<&[u8]>,
    status: &[u8],
    percent: i64,
    resolve_group: impl Fn(&[u8]) -> i32,
) -> Vec<HistoryChunk> {
    let mut prefix = Vec::new();
    if let Some(title_bytes) = title
        && !title_bytes.is_empty()
    {
        let highlight =
            ProgressStatus::parse(status).map_or(0, |st| resolve_group(st.highlight_group()));
        prefix.push(HistoryChunk::from_bytes(title_bytes, highlight));
        prefix.push(HistoryChunk::from_bytes(b": ", 0));
    }
    if percent > 0 {
        let mut buffer = [0u8; 10];
        let pct_len = format_progress_percent(percent, &mut buffer);
        let highlight = resolve_group(b"WarningMsg");
        prefix.push(HistoryChunk::from_bytes(&buffer[..pct_len], highlight));
    }
    prefix
}
/// Typed status for `nvim_echo` / `:echomsg` progress notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProgressStatus {
    Success,
    Failed,
    Running,
    Cancel,
}

impl ProgressStatus {
    fn parse(bytes: &[u8]) -> Option<Self> {
        match bytes {
            b"success" => Some(Self::Success),
            b"failed" => Some(Self::Failed),
            b"running" => Some(Self::Running),
            b"cancel" => Some(Self::Cancel),
            _ => None,
        }
    }

    const fn highlight_group(self) -> &'static [u8] {
        match self {
            Self::Success => b"OkMsg",
            Self::Failed => b"ErrorMsg",
            Self::Running => b"MoreMsg",
            Self::Cancel => b"WarningMsg",
        }
    }
}

/// Views a `Highlighted` chunk list as a safe slice when non-empty.
///
/// # Safety
/// If `message.size > 0`, `message.items` must be valid for `message.size` contiguous `Chunk`s.
unsafe fn highlighted_chunks(message: &Highlighted) -> &[Chunk] {
    if message.size == 0 || message.items.is_null() {
        &[]
    } else {
        // SAFETY: Caller guarantees `message.items` points to `message.size` valid `Chunk`s.
        unsafe { core::slice::from_raw_parts(message.items, message.size) }
    }
}

unsafe fn progress_format(message: Highlighted, data: *mut MessageData) -> Highlighted {
    // SAFETY: Caller guarantees `data` is a valid `MessageData` pointer and `message` holds valid chunks.
    unsafe {
        let d = &*data;
        let title = (d.title.size != 0 && !d.title.data.is_null())
            .then(|| core::slice::from_raw_parts(d.title.data, d.title.size));
        let status = if d.status.data.is_null() {
            &[][..]
        } else {
            core::ffi::CStr::from_ptr(d.status.data.cast()).to_bytes()
        };
        let prefix = format_progress_prefix_chunks(title, status, d.percent, |group| {
            crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                group.as_ptr(),
                group.len(),
            )
        });
        if prefix.is_empty() {
            return message;
        }
        let existing = highlighted_chunks(&message);
        let mut combined = Vec::with_capacity(prefix.len() + existing.len());
        for chunk in prefix {
            combined.push(Chunk {
                text: alloc_api_string(chunk.bytes()),
                highlight: chunk.highlight,
            });
        }
        for chunk in existing {
            let slice = if chunk.text.data.is_null() || chunk.text.size == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(chunk.text.data, chunk.text.size)
            };
            combined.push(Chunk {
                text: alloc_api_string(slice),
                highlight: chunk.highlight,
            });
        }
        let (items, size, capacity) = alloc_c_slice(&combined);
        Highlighted {
            size,
            capacity,
            items,
        }
    }
}
#[allow(clippy::too_many_arguments)] // Preserve the connected Native message contract.
unsafe fn multihl(
    mut id: crate::script::api_object::ApiObject,
    chunks: Highlighted,
    kind: *const u8,
    history: bool,
    err: bool,
    data: *mut MessageData,
    clear: *mut bool,
) -> crate::script::api_object::ApiObject {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if id.kind == retired::K_OBJECT_TYPE_NIL {
            let next = host::next_id().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
            id = integer(next);
        } else if let Some(id_val) = api_object_integer(id)
            && !(id_val > 0 && id_val < host::next_id().load(core::sync::atomic::Ordering::Relaxed))
        {
            std::process::abort();
        }
        let kind_cstr = (!kind.is_null()).then(|| core::ffi::CStr::from_ptr(kind.cast()));
        let progress = kind_cstr == Some(c"progress");
        if progress && host::progress_target().load(core::sync::atomic::Ordering::Relaxed) & 1 == 0
        {
            *clear = true;
            return id;
        }
        reovim_base::editor_globals::adjust_no_wait_return(1);
        start();
        if reovim_base::editor_globals::msg_silent() == 0 {
            clear_eos();
        }
        let mut need_clear = false;
        if !kind.is_null() {
            set_kind(kind);
        }
        reovim_base::editor_globals::set_msg_ext_skip_flush(true);
        host::set_message_id(id);

        let mut progress_owned: Option<Vec<HistoryChunk>> = None;
        if progress && !data.is_null() {
            let d = &*data;
            let title = (d.title.size != 0 && !d.title.data.is_null())
                .then(|| core::slice::from_raw_parts(d.title.data, d.title.size));
            let status = if d.status.data.is_null() {
                &[][..]
            } else {
                core::ffi::CStr::from_ptr(d.status.data.cast()).to_bytes()
            };
            let mut prefix = format_progress_prefix_chunks(title, status, d.percent, |group| {
                crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_check_group(
                    group.as_ptr(),
                    group.len(),
                )
            });
            if !prefix.is_empty() {
                *clear = true;
                prefix.extend(copy_highlighted_chunks(chunks));
                progress_owned = Some(prefix);
            }
        }

        if let Some(owned) = progress_owned {
            for chunk in &owned {
                host::multihl().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if err {
                    let text_cstr =
                        core::ffi::CStr::from_bytes_until_nul(&chunk.text).unwrap_or(c"");
                    error_cstr(text_cstr, kind_cstr, chunk.highlight, true);
                } else {
                    multiline_bytes(chunk.bytes(), chunk.highlight, true, false, &mut need_clear);
                }
                debug_assert!(
                    !host::ui_ext_messages()
                        || kind.is_null()
                        || host::kind()
                            .load(core::sync::atomic::Ordering::Relaxed)
                            .cast_const()
                            == kind
                );
            }
            if history && chunks.size != 0 {
                push_history_chunks(owned, false);
            }
        } else {
            for &chunk in highlighted_chunks(&chunks) {
                host::multihl().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                if err {
                    let text_cstr = if chunk.text.data.is_null() {
                        c""
                    } else {
                        core::ffi::CStr::from_ptr(chunk.text.data.cast())
                    };
                    error_cstr(text_cstr, kind_cstr, chunk.highlight, true);
                } else {
                    let slice = if chunk.text.data.is_null() || chunk.text.size == 0 {
                        &[]
                    } else {
                        core::slice::from_raw_parts(chunk.text.data, chunk.text.size)
                    };
                    multiline_bytes(slice, chunk.highlight, true, false, &mut need_clear);
                }
                debug_assert!(
                    !host::ui_ext_messages()
                        || kind.is_null()
                        || host::kind()
                            .load(core::sync::atomic::Ordering::Relaxed)
                            .cast_const()
                            == kind
                );
            }
            if history && chunks.size != 0 {
                let owned = copy_highlighted_chunks(chunks);
                push_history_chunks(owned, false);
                if progress {
                    *clear = true;
                } else {
                    free_highlighted(chunks);
                }
            }
        }
        reovim_base::editor_globals::set_msg_ext_skip_flush(false);
        host::multihl().store(0, core::sync::atomic::Ordering::Relaxed);
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        end();
        id
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MessagesPolicy {
    flags: i32,
    wait: i32,
    history: i32,
    target: i32,
}

fn parse_nonneg_i32_bytes(mut rest: &[u8]) -> (i32, &[u8]) {
    let mut val: i32 = 0;
    let mut overflow = false;
    while let Some((&b, tail)) = rest.split_first() {
        if !b.is_ascii_digit() {
            break;
        }
        let d = i32::from(b - b'0');
        if let Some(next) = val.checked_mul(10).and_then(|v| v.checked_add(d)) {
            val = next;
        } else {
            overflow = true;
        }
        rest = tail;
    }
    (if overflow { i32::MAX } else { val }, rest)
}

fn parse_messages_policy(mut rest: &[u8]) -> Option<MessagesPolicy> {
    let mut flags = 0;
    let mut wait = 0;
    let mut history = 0;
    let mut target = 0;
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix(b"hit-enter") {
            rest = after;
            flags |= retired::POLICY_FLAGS[0];
        } else if let Some(after) = rest.strip_prefix(b"wait:")
            && after.first().is_some_and(u8::is_ascii_digit)
        {
            let (v, tail) = parse_nonneg_i32_bytes(after);
            wait = v;
            rest = tail;
            flags |= retired::POLICY_FLAGS[1];
        } else if let Some(after) = rest.strip_prefix(b"history:")
            && after.first().is_some_and(u8::is_ascii_digit)
        {
            let (v, tail) = parse_nonneg_i32_bytes(after);
            history = v;
            rest = tail;
            flags |= retired::POLICY_FLAGS[2];
        } else if let Some(mut after) = rest.strip_prefix(b"progress:") {
            flags |= retired::POLICY_FLAGS[3];
            if let Some(tail) = after.strip_prefix(b"c") {
                target |= 1;
                after = tail;
            }
            rest = after;
        }
        match rest.first() {
            None => {}
            Some(b',') => rest = &rest[1..],
            Some(_) => return None,
        }
    }
    if flags & (retired::POLICY_FLAGS[0] | retired::POLICY_FLAGS[1]) == 0
        || flags & retired::POLICY_FLAGS[2] == 0
    {
        return None;
    }
    if !(0..=10000).contains(&history) || !(0..=10000).contains(&wait) {
        return None;
    }
    Some(MessagesPolicy {
        flags,
        wait,
        history,
        target,
    })
}

fn policy() -> i32 {
    let opt_ptr = host::read_global(host::messages_option());
    // SAFETY: `host::messages_option()` points to the live NUL-terminated `'messagesopt'` string.
    let opt = unsafe { core::ffi::CStr::from_ptr(opt_ptr.cast()).to_bytes() };
    let Some(parsed) = parse_messages_policy(opt) else {
        return 0;
    };
    host::message_flags().store(parsed.flags, core::sync::atomic::Ordering::Relaxed);
    host::message_wait().store(parsed.wait, core::sync::atomic::Ordering::Relaxed);
    host::progress_target().store(parsed.target, core::sync::atomic::Ordering::Relaxed);
    HISTORY.with(|h| h.borrow_mut().set_maximum(parsed.history));
    1
}
fn string_object(text: ApiString) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 4,
        data: crate::script::api_object::ApiData { string: text },
    }
}
fn array_object(
    array: crate::script::api_object::ApiArray,
) -> crate::script::api_object::ApiObject {
    crate::script::api_object::ApiObject {
        kind: 5,
        data: crate::script::api_object::ApiData { array },
    }
}
fn emit_history_entry_chunks(entry: &HistoryEntry) {
    let id = integer(host::next_id().fetch_add(1, core::sync::atomic::Ordering::Relaxed));
    reovim_base::editor_globals::adjust_no_wait_return(1);
    start();
    if reovim_base::editor_globals::msg_silent() == 0 {
        clear_eos();
    }
    let kind_cstr = entry
        .kind
        .as_deref()
        .and_then(|v| core::ffi::CStr::from_bytes_until_nul(v).ok());
    if let Some(k) = kind_cstr {
        set_kind(k.as_ptr().cast());
    }
    reovim_base::editor_globals::set_msg_ext_skip_flush(true);
    host::set_message_id(id);
    let mut need_clear = false;
    for chunk in &entry.chunks {
        host::multihl().fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        multiline_bytes(chunk.bytes(), chunk.highlight, true, false, &mut need_clear);
    }
    reovim_base::editor_globals::set_msg_ext_skip_flush(false);
    host::multihl().store(0, core::sync::atomic::Ordering::Relaxed);
    reovim_base::editor_globals::adjust_no_wait_return(-1);
    end();
}

fn with_history_api_array<R>(
    snapshot: &[HistoryEntry],
    f: impl FnOnce(crate::script::api_object::ApiArray) -> R,
) -> R {
    use crate::script::api_object::{ApiArray, ApiData, ApiObject};
    let mut all_parts: Vec<Vec<[ApiObject; 3]>> = snapshot
        .iter()
        .map(|item| {
            item.chunks
                .iter()
                .map(|chunk| {
                    let attr = host::syn_id2attr(chunk.highlight);
                    let bytes = chunk.bytes();
                    let text = ApiString {
                        data: if bytes.is_empty() {
                            ptr::null_mut()
                        } else {
                            bytes.as_ptr().cast_mut()
                        },
                        size: bytes.len(),
                    };
                    [
                        integer(i64::from(attr)),
                        string_object(text),
                        integer(i64::from(chunk.highlight)),
                    ]
                })
                .collect()
        })
        .collect();
    let mut all_contents: Vec<Vec<ApiObject>> = all_parts
        .iter_mut()
        .map(|parts| {
            parts
                .iter_mut()
                .map(|part| {
                    array_object(ApiArray {
                        size: 3,
                        capacity: 3,
                        items: part.as_mut_ptr(),
                    })
                })
                .collect()
        })
        .collect();
    let mut entry_tuples: Vec<[ApiObject; 3]> = snapshot
        .iter()
        .zip(all_contents.iter_mut())
        .map(|(item, content)| {
            let kind_str = item.kind_bytes().map_or(
                ApiString {
                    data: ptr::null_mut(),
                    size: 0,
                },
                |bytes| ApiString {
                    data: if bytes.is_empty() {
                        ptr::null_mut()
                    } else {
                        bytes.as_ptr().cast_mut()
                    },
                    size: bytes.len(),
                },
            );
            let content_arr = ApiArray {
                size: content.len(),
                capacity: content.capacity(),
                items: if content.is_empty() {
                    ptr::null_mut()
                } else {
                    content.as_mut_ptr()
                },
            };
            [
                string_object(kind_str),
                array_object(content_arr),
                ApiObject {
                    kind: 1,
                    data: ApiData {
                        boolean: item.append,
                    },
                },
            ]
        })
        .collect();
    let mut entries_items: Vec<ApiObject> = entry_tuples
        .iter_mut()
        .map(|tuple| {
            array_object(ApiArray {
                size: 3,
                capacity: 3,
                items: tuple.as_mut_ptr(),
            })
        })
        .collect();
    let array = ApiArray {
        size: entries_items.len(),
        capacity: entries_items.capacity(),
        items: if entries_items.is_empty() {
            ptr::null_mut()
        } else {
            entries_items.as_mut_ptr()
        },
    };
    f(array)
}

fn show_history(only_recent: bool, address_count: i32, lastline: i32) {
    let ext_messages = host::ui_ext_messages();
    let snapshot = HISTORY.with(|h| {
        h.borrow()
            .snapshot_for_command(only_recent, address_count, lastline)
    });
    let mut ext_entries = Vec::new();
    for item in &snapshot {
        if ext_messages && reovim_base::editor_globals::msg_silent() == 0 {
            ext_entries.push(item.clone());
        }
        if redirecting() || !ext_messages {
            reovim_base::editor_globals::add_msg_silent(i32::from(ext_messages));
            emit_history_entry_chunks(item);
            reovim_base::editor_globals::add_msg_silent(-(i32::from(ext_messages)));
        }
    }
    if !ext_entries.is_empty() {
        with_history_api_array(&ext_entries, |entries| {
            // SAFETY: `entries` borrows live `ext_entries` slices for the synchronous UI call.
            unsafe {
                retired::ui_call_msg_history_show(entries, only_recent);
            }
        });
    }
}
export!(reovim_format_progress_message,(message:Highlighted,data:*mut MessageData)->Highlighted, {progress_format(message,data)});
export!(reovim_msg_multihl,(id:crate::script::api_object::ApiObject,chunks:Highlighted,kind:*const u8,history:bool,err:bool,data:*mut MessageData,clear:*mut bool)->crate::script::api_object::ApiObject, {multihl(id,chunks,kind,history,err,data,clear)});
export!(safe reovim_messagesopt_changed,()->i32, {policy()});
export!(reovim_ex_messages,(command:*mut crate::value::abi_types::ExCommand)->(), {
    let cmd = &*command;
    let arg = if cmd.arg.is_null() {
        c""
    } else {
        core::ffi::CStr::from_ptr(cmd.arg.cast())
    };
    if arg == c"clear" {
        clear_history(if cmd.address_count != 0 { cmd.lastline } else { 0 });
    } else if !arg.to_bytes().is_empty() {
        error_cstr(
            core::ffi::CStr::from_ptr(host::invalid_argument().cast()),
            Some(c"emsg"),
            host::error_highlight(),
            false,
        );
    } else {
        show_history(cmd.skip != 0, cmd.address_count, cmd.lastline);
    }
});
#[inline]
fn is_coffee_make_arg(arg: &[u8]) -> bool {
    arg.starts_with(b"coffee")
}

export!(reovim_msg_make,(text:*const u8)->(), {
    let trimmed = crate::text::reovim_text_skipwhite(text);
    let arg = core::ffi::CStr::from_ptr(trimmed.cast()).to_bytes();
    if is_coffee_make_arg(arg) {
        put_character(10, 0);
        for &byte in b"Plon#dqg#vxjduB" {
            put_character(i32::from(byte) - 3, 0);
        }
    }
});

fn warning_cstr(text: &core::ffi::CStr, highlight: bool, history: bool) {
    if reovim_base::editor_globals::msg_silent() != 0 {
        return;
    }
    let saved = reovim_base::editor_globals::msg_hist_off();
    reovim_base::editor_globals::set_msg_hist_off(!history);
    reovim_base::editor_globals::adjust_no_wait_return(1);
    host::v_set_cstr(host::warning_index(), text);
    clear_keep_msg_text();
    reovim_base::editor_globals::set_keep_msg_hl_id(if highlight {
        host::warning_highlight()
    } else {
        0
    });
    if host::kind()
        .load(core::sync::atomic::Ordering::Relaxed)
        .is_null()
    {
        set_kind(c"wmsg".as_ptr().cast());
    }
    if message_cstr(
        text,
        reovim_base::editor_globals::keep_msg_hl_id(),
        false,
        false,
    ) && reovim_base::editor_globals::msg_scrolled() == 0
    {
        keep_message_bytes(
            Some(text.to_bytes()),
            reovim_base::editor_globals::keep_msg_hl_id(),
        );
    }
    reovim_base::editor_globals::set_msg_didout(false);
    reovim_base::editor_globals::set_msg_nowait(true);
    reovim_base::editor_globals::set_msg_col(0);
    reovim_base::editor_globals::adjust_no_wait_return(-1);
    reovim_base::editor_globals::set_msg_hist_off(saved);
}
fn confirm_message() {
    CONFIRM.with(|c| c.borrow_mut().used += 1);
    let text = CONFIRM.with(|c| c.borrow().text.clone());
    if let Some(text) = text {
        set_kind(c"confirm".as_ptr().cast());
        puts_bytes(&text[..text.len().saturating_sub(1)], retired::HLF_M, false);
    }
    CONFIRM.with(|c| c.borrow_mut().used -= 1);
}
fn repeat() {
    if host::ui_ext_messages() {
        return;
    }
    if host::state_val() == retired::MODE_ASKMORE {
        more_message(true);
        reovim_base::editor_globals::set_msg_row(host::rows_val() - 1);
    } else if host::state_val() & host::command_mode() != 0
        && CONFIRM.with(|c| c.borrow().has_text())
    {
        confirm_message();
        reovim_base::editor_globals::set_msg_row(host::rows_val() - 1);
    } else if host::state_val() == retired::MODE_EXTERNCMD {
        // SAFETY: Main-thread UI cursor positioning upcall.
        unsafe {
            crate::upcalls_l6_ui::reovim_upcall_l6u_grid_cursor_goto(
                1,
                reovim_base::editor_globals::msg_row(),
                reovim_base::editor_globals::msg_col(),
            );
        }
    } else if host::state_val() == retired::MODE_HITRETURN
        || host::state_val() == retired::MODE_SETWSIZE
    {
        if reovim_base::editor_globals::msg_row() == host::rows_val() - 1 {
            reovim_base::editor_globals::set_msg_didout(false);
            reovim_base::editor_globals::set_msg_col(0);
            if reovim_base::editor_globals::msg_silent() == 0 {
                clear_eos();
            }
        }
        hit_return(false);
        reovim_base::editor_globals::set_msg_row(host::rows_val() - 1);
    }
}
fn show_scroll() {
    if host::ui_ext_messages() {
        show_history(true, 0, 0);
        return;
    }
    let has_prev = SCROLLBACK.with(|sb| sb.borrow().last_line_start().is_some_and(|i| i > 0));
    if !has_prev {
        host::beep(retired::K_OPT_BO_FLAG_MESS);
    } else {
        more_prompt(i32::from(b'G'));
        wait_return(0);
    }
}
export!(reovim_give_warning,(text:*const u8,highlight:bool,history:bool)->(), {
    warning_cstr(core::ffi::CStr::from_ptr(text.cast()), highlight, history);
});
export!(safe reovim_repeat_message,()->(), {repeat()});
export!(safe reovim_show_sb_text,()->(), {show_scroll()});

fn copy_character_slice(bytes: &[u8], out: &mut [u8], lower: bool) -> usize {
    if lower {
        let (_, ch) = crate::utf8::decode_with_length_slice(bytes);
        let code = crate::value::mbyte::reovim_mb_tolower(ch);
        crate::unicode::char2bytes_slice(code, out)
    } else {
        let len = (cluster_slice(bytes, false) as usize)
            .min(bytes.len())
            .min(out.len());
        out[..len].copy_from_slice(&bytes[..len]);
        len
    }
}
/// Pure Safe Rust measurement of `:confirm` dialog button and hotkey buffer sizes,
/// recording which button slots (up to 30) declare an explicit `&` hotkey.
fn measure_dialog_buttons(
    buttons: &[u8],
    hotkeys: &mut [bool; 30],
    mb_maxbytes: usize,
    char_len: impl Fn(&[u8]) -> usize,
) -> (usize, usize) {
    let mut hotkey_length = mb_maxbytes;
    hotkeys[0] = false;
    let mut button_length = 0usize;
    let mut index = 0usize;
    let mut pos = 0usize;
    while pos < buttons.len() {
        if buttons[pos] == b'\n' {
            button_length += 3;
            hotkey_length += mb_maxbytes;
            if index < 29 {
                index += 1;
                hotkeys[index] = false;
            }
        } else if buttons[pos] == b'&' {
            pos += 1;
            button_length += 1;
            if index < 29 {
                hotkeys[index] = true;
            }
            if pos >= buttons.len() {
                break;
            }
        }
        let step = char_len(&buttons[pos..]).clamp(1, buttons.len() - pos);
        pos += step;
    }
    button_length += buttons.len() + 3;
    hotkey_length += 1;
    if !hotkeys[0] {
        button_length += 2;
    }
    (button_length, hotkey_length)
}

/// Pure Safe Rust formatter building both the display prompt (e.g. `"[Y]es, (N)o: \0"`)
/// and the NUL-terminated lowercased hotkeys byte list for `:confirm` dialogs.
fn format_confirm_buttons_and_hotkeys(
    buttons: &[u8],
    mut default: i32,
    hotkeys_present: &[bool; 30],
    char_len: impl Fn(&[u8]) -> usize,
    mut copy_char: impl FnMut(&[u8], bool, &mut Vec<u8>),
) -> (Vec<u8>, Vec<u8>) {
    let mut formatted = Vec::with_capacity(buttons.len() + 16);
    let mut hotkeys = Vec::with_capacity(32);
    let mut current_hotkey_start = 0usize;
    if !buttons.is_empty() {
        copy_char(buttons, true, &mut hotkeys);
    }
    let mut first = !hotkeys_present[0];
    let mut index = 0usize;
    let mut pos = 0usize;
    while pos < buttons.len() {
        let b = buttons[pos];
        if b == b'\n' {
            formatted.extend_from_slice(b", ");
            current_hotkey_start = hotkeys.len();
            if pos + 1 < buttons.len() {
                copy_char(&buttons[pos + 1..], true, &mut hotkeys);
            }
            if default != 0 {
                default -= 1;
            }
            if index < 29 {
                index += 1;
                if !hotkeys_present[index] {
                    first = true;
                }
            }
        } else if b == b'&' || first {
            if b == b'&' {
                pos += 1;
                if pos >= buttons.len() {
                    break;
                }
            }
            first = false;
            if buttons[pos] == b'&' {
                formatted.push(b'&');
            } else {
                formatted.push(if default == 1 { b'[' } else { b'(' });
                copy_char(&buttons[pos..], false, &mut formatted);
                formatted.push(if default == 1 { b']' } else { b')' });
                hotkeys.truncate(current_hotkey_start);
                copy_char(&buttons[pos..], true, &mut hotkeys);
            }
        } else {
            copy_char(&buttons[pos..], false, &mut formatted);
        }
        let step = char_len(&buttons[pos..]).clamp(1, buttons.len() - pos);
        pos += step;
    }
    formatted.extend_from_slice(b": \0");
    hotkeys.push(0);
    (formatted, hotkeys)
}

fn show_dialog_bytes(text_bytes: &[u8], buttons_bytes: &[u8], default: i32) -> Vec<u8> {
    let mut hotkeys_present = [false; 30];
    let _ = measure_dialog_buttons(
        buttons_bytes,
        &mut hotkeys_present,
        retired::MB_MAXBYTES as usize,
        crate::utf8::byte_length_slice,
    );
    let (formatted_buttons, hotkeys) = format_confirm_buttons_and_hotkeys(
        buttons_bytes,
        default,
        &hotkeys_present,
        crate::utf8::byte_length_slice,
        |s, lower, out| {
            let mut tmp = [0u8; 32];
            let n = copy_character_slice(s, &mut tmp, lower);
            out.extend_from_slice(&tmp[..n.min(tmp.len())]);
        },
    );
    let ext_messages = host::ui_ext_messages();
    CONFIRM.with(|c| {
        c.borrow_mut()
            .set_dialog(text_bytes, ext_messages, formatted_buttons)
    });
    confirm_message();
    hotkeys
}

fn dialog_bytes(text_bytes: &[u8], buttons_bytes: &[u8], default: i32, ex_command: bool) -> i32 {
    if reovim_base::editor_globals::silent_mode() {
        return default;
    }
    let saved_silent = reovim_base::editor_globals::msg_silent();
    let old_state = host::state_val();
    reovim_base::editor_globals::set_msg_silent(0);
    reovim_base::editor_globals::adjust_no_wait_return(1);
    let hotkeys = show_dialog_bytes(text_bytes, buttons_bytes, default);
    let result;
    // SAFETY: Main-thread dialog input loop invokes L5 input upcalls with live prompt buffers.
    unsafe {
        loop {
            if host::ui_count_val() == 0
                && crate::upcalls_l5_input::reovim_upcall_l5i_os_input_available() == 0
            {
                result = default;
                break;
            }
            let mut buttons_buf = CONFIRM.with(|c| c.borrow().buttons_or_empty());
            let code = crate::upcalls_l5_input::reovim_upcall_l5i_prompt_for_input(
                buttons_buf.as_mut_ptr(),
                retired::HLF_M,
                true,
                ptr::null_mut(),
            );
            if matches!(code, 13 | 0) {
                result = default;
                break;
            }
            if matches!(code, 3 | 27) {
                result = 0;
                break;
            }
            if code < 0 {
                reovim_base::editor_globals::set_msg_didout(false);
                reovim_base::editor_globals::set_msg_didany(false);
                continue;
            }
            if code == 58 && ex_command {
                result = default;
                crate::upcalls_l5_input::reovim_upcall_l5i_buf_ins_char_typebuf(58, 0, false);
                break;
            }
            let code = crate::value::mbyte::reovim_mb_tolower(code);
            let hotkeys_bytes = &hotkeys[..hotkeys.len().saturating_sub(1)];
            if let Some(selected) = find_dialog_hotkey(
                hotkeys_bytes,
                code,
                |s| crate::utf8::decode_with_length_slice(s).1,
                |s| cluster_slice(s, false) as usize,
            ) {
                result = selected;
                break;
            }
            reovim_base::editor_globals::set_msg_didout(false);
            reovim_base::editor_globals::set_msg_didany(false);
        }
    }
    CONFIRM.with(|c| c.borrow_mut().clear_text());
    reovim_base::editor_globals::set_msg_silent(saved_silent);
    host::set_state(old_state);
    host::set_mouse();
    reovim_base::editor_globals::adjust_no_wait_return(-1);
    host::set_wait_return(false);
    reovim_base::editor_globals::set_emsg_on_display(false);
    reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
    reovim_base::editor_globals::set_msg_col(0);
    if reovim_base::editor_globals::msg_silent() == 0 {
        clear_eos();
    }
    reovim_base::editor_globals::set_lines_left(-1);
    result
}
/// Typed prompt variants for `vim_dialog_yesno*` confirmations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum YesNoDialog {
    Binary,
    WithCancel,
    WithAllCancel,
}

/// Typed Neovim `VIM_*` return codes for confirmation dialogs.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DialogResult {
    Yes = 2,
    No = 3,
    Cancel = 4,
    All = 5,
    DiscardAll = 6,
}

impl YesNoDialog {
    const fn labels(self) -> &'static core::ffi::CStr {
        match self {
            Self::Binary => c"&Yes\n&No",
            Self::WithCancel => c"&Yes\n&No\n&Cancel",
            Self::WithAllCancel => c"&Yes\n&No\nSave &All\n&Discard All\n&Cancel",
        }
    }

    const fn map_selection(self, choice: i32) -> DialogResult {
        match (self, choice) {
            (_, 1) => DialogResult::Yes,
            (_, 2) => DialogResult::No,
            (Self::WithAllCancel, 3) => DialogResult::All,
            (Self::WithAllCancel, 4) => DialogResult::DiscardAll,
            (Self::Binary, _) => DialogResult::No,
            (Self::WithCancel | Self::WithAllCancel, _) => DialogResult::Cancel,
        }
    }
}

fn yesno_bytes(text_bytes: &[u8], default: i32, kind: YesNoDialog) -> i32 {
    let choice = dialog_bytes(text_bytes, kind.labels().to_bytes(), default, false);
    kind.map_selection(choice) as i32
}
export!(reovim_copy_char,(text:*const u8,output:*mut u8,lower:bool)->i32, {
    let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
    let mut tmp = [0u8; 64];
    let len = copy_character_slice(bytes, &mut tmp, lower);
    ptr::copy_nonoverlapping(tmp.as_ptr(), output, len);
    len as i32
});
export!(reovim_do_dialog,(_kind:i32,_title:*const u8,text:*const u8,buttons:*const u8,default:i32,_field:*const u8,ex_command:i32)->i32, {
    dialog_bytes(
        core::ffi::CStr::from_ptr(text.cast()).to_bytes(),
        core::ffi::CStr::from_ptr(buttons.cast()).to_bytes(),
        default,
        ex_command != 0,
    )
});
export!(reovim_vim_dialog_yesno,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32, {
    yesno_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), default, YesNoDialog::Binary)
});
export!(reovim_vim_dialog_yesnocancel,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32, {
    yesno_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), default, YesNoDialog::WithCancel)
});
export!(reovim_vim_dialog_yesnoallcancel,(_kind:i32,_title:*mut u8,text:*mut u8,default:i32)->i32, {
    yesno_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), default, YesNoDialog::WithAllCancel)
});

fn ascii_character(byte: u8) -> u32 {
    u32::from_ne_bytes([byte, 0, 0, 0])
}

/// Safe Rust leading/trailing whitespace bounds for `:list` / `:print` rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ListWhitespaceBounds {
    /// Exclusive end index of leading `[ \t]+` when followed by non-whitespace.
    lead_end: Option<usize>,
    /// Inclusive start index of trailing `[ \t]*` at end of line.
    trail_start: Option<usize>,
}

impl ListWhitespaceBounds {
    fn compute(bytes: &[u8], track_lead: bool, track_trail: bool) -> Self {
        let trail_start = if track_trail {
            let mut end = bytes.len();
            while end > 0 && matches!(bytes[end - 1], b' ' | b'\t') {
                end -= 1;
            }
            Some(end)
        } else {
            None
        };
        let lead_end = if track_lead {
            bytes.iter().position(|&b| !matches!(b, b' ' | b'\t'))
        } else {
            None
        };
        Self {
            lead_end,
            trail_start,
        }
    }

    #[inline]
    fn is_leading(self, idx: usize) -> bool {
        self.lead_end.is_some_and(|end| idx < end)
    }

    #[inline]
    fn is_trailing(self, idx: usize) -> bool {
        self.trail_start.is_some_and(|start| idx >= start)
    }
}

#[inline]
fn is_multispace_at(bytes: &[u8], idx: usize, col: i32) -> bool {
    bytes.get(idx) == Some(&b' ')
        && (bytes.get(idx + 1) == Some(&b' ')
            || (col > 0 && idx > 0 && bytes.get(idx - 1) == Some(&b' ')))
}

#[inline]
fn cycle_schar_list(list: &[u32], pos: &mut usize) -> u32 {
    let sc = list[*pos];
    *pos += 1;
    if *pos >= list.len() || list[*pos] == 0 {
        *pos = 0;
    }
    sc
}

#[inline]
fn resolve_list_tab_chars(
    chars: &crate::options::ListChars,
    is_leading: bool,
    extra: i32,
) -> (u32, u32, u32) {
    let (first, second, last) = if is_leading && chars.leadtab1 != 0 {
        (chars.leadtab1, chars.leadtab2, chars.leadtab3)
    } else {
        (chars.tab1, chars.tab2, chars.tab3)
    };
    let sc = if extra == 0 && last != 0 { last } else { first };
    (sc, second, last)
}

struct ListSpaceContext<'a> {
    chars: &'a crate::options::ListChars,
    bounds: ListWhitespaceBounds,
    list: bool,
    leadmultispace: Option<&'a [u32]>,
    multispace: Option<&'a [u32]>,
}

impl ListSpaceContext<'_> {
    #[inline]
    fn resolve(&self, idx: usize, spaces: bool, space_position: &mut usize) -> (u32, i32) {
        if self.bounds.is_leading(idx)
            && spaces
            && let Some(lms) = self.leadmultispace
        {
            (cycle_schar_list(lms, space_position), retired::HLF_0)
        } else if self.bounds.is_leading(idx) && self.chars.lead != 0 {
            (self.chars.lead, retired::HLF_0)
        } else if self.bounds.is_trailing(idx) {
            (self.chars.trail, retired::HLF_0)
        } else if spaces && let Some(ms) = self.multispace {
            (cycle_schar_list(ms, space_position), retired::HLF_0)
        } else if self.list && self.chars.space != 0 {
            (self.chars.space, retired::HLF_0)
        } else {
            (ascii_character(b' '), 0)
        }
    }
}

/// Converts a NUL-terminated `schar_T*` array (from `ListChars::{multispace,leadmultispace}`)
/// into a borrowed slice up to its terminating `0`.
unsafe fn schar_cslice<'a>(ptr: *const u32) -> Option<&'a [u32]> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: Caller passes a valid NUL-terminated `schar_T` array from `ListChars`.
    unsafe {
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        (len > 0).then(|| core::slice::from_raw_parts(ptr, len))
    }
}

fn print_line_bytes(bytes: &[u8], mut list: bool) {
    use reovim_base::typed_refs::{buf, win};
    let Some(curwin) = crate::value::window::host::curwin_live() else {
        return;
    };
    if curwin.read(win::LIST) != 0 {
        list = true;
    }
    let chars = curwin.read(win::LIST_CHAR_STATE);
    // SAFETY: Main-thread message subsystem state and `ListChars` pointers uphold Neovim invariants.
    unsafe {
        let leadmultispace = schar_cslice(chars.leadmultispace);
        let multispace = schar_cslice(chars.multispace);
        let bounds = if list {
            ListWhitespaceBounds::compute(
                bytes,
                chars.lead != 0 || leadmultispace.is_some() || chars.leadtab1 != 0,
                chars.trail != 0,
            )
        } else {
            ListWhitespaceBounds {
                lead_end: None,
                trail_start: None,
            }
        };

        if bytes.is_empty() && !(list && chars.eol != 0) {
            put_character(32, 0);
        }

        let mut pos = 0usize;
        let mut col = 0i32;
        let mut extra = 0i32;
        let mut extra_char = 0u32;
        let mut final_char = 0u32;
        let mut extra_buf = [0u8; 16];
        let mut extra_pos = 0usize;
        let mut extra_len = 0usize;
        let mut highlight = 0i32;
        let mut spaces = false;
        let mut space_position = 0usize;
        let mut emitted_eol = false;

        loop {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let sc;
            if extra > 0 {
                extra -= 1;
                if extra == 0 && final_char != 0 {
                    sc = final_char;
                } else if extra_char != 0 {
                    sc = extra_char;
                } else if extra_pos < extra_len {
                    sc = ascii_character(extra_buf[extra_pos]);
                    extra_pos += 1;
                } else {
                    sc = 0;
                }
            } else {
                if emitted_eol {
                    break;
                }
                let rest = &bytes[pos..];
                let length = cluster_slice(rest, false);
                if length > 1 {
                    let clen = length as usize;
                    col += unicode_cells_slice(rest);
                    let mut buffer = [0u8; 22];
                    let buf_len = if length >= retired::MB_MAXBYTES {
                        buffer[0] = b'?';
                        1
                    } else if chars.nbsp != 0
                        && list
                        && matches!(crate::utf8::decode_with_length_slice(rest).1, 160 | 0x202f)
                    {
                        crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(
                            buffer.as_mut_ptr(),
                            chars.nbsp,
                        )
                    } else {
                        let copy_len = clen.min(rest.len()).min(buffer.len() - 1);
                        buffer[..copy_len].copy_from_slice(&rest[..copy_len]);
                        copy_len
                    };
                    puts_bytes(&buffer[..buf_len], 0, false);
                    pos = (pos + clen).min(bytes.len());
                    continue;
                }
                highlight = 0;
                let idx = pos;
                let code = bytes.get(idx).copied().unwrap_or(0);
                if idx < bytes.len() {
                    pos += 1;
                }
                if code >= 128 {
                    col += host::char2cells(i32::from(code));
                    put_character(i32::from(code), 0);
                    continue;
                }
                extra_char = 0;
                final_char = 0;
                extra_pos = 0;
                extra_len = 0;
                if list {
                    spaces = is_multispace_at(bytes, idx, col);
                    if !spaces {
                        space_position = 0;
                    }
                }
                if code == b'\t' && (!list || chars.tab1 != 0) {
                    let (ts, vts) =
                        crate::value::window::host::curbuf_live().map_or((8, ptr::null()), |b| {
                            (
                                b.read(buf::TABSTOP_VALUE),
                                b.read(buf::TABSTOPS).cast_const(),
                            )
                        });
                    extra = crate::render::reovim_tabstop_padding(col, ts, vts) - 1;
                    if !list {
                        sc = ascii_character(b' ');
                        extra_char = sc;
                    } else {
                        let (first, second, last) =
                            resolve_list_tab_chars(&chars, bounds.is_leading(idx), extra);
                        sc = first;
                        extra_char = second;
                        final_char = last;
                        highlight = retired::HLF_0;
                    }
                } else if code == 0 && list && chars.eol != 0 {
                    emitted_eol = true;
                    sc = chars.eol;
                    highlight = retired::HLF_AT;
                } else if code != 0 && host::chartab_byte(code) & 7 > 1 {
                    extra = i32::from(host::chartab_byte(code) & 7) - 1;
                    let tlen = translated_copy(i32::from(code), true, &mut extra_buf);
                    if tlen > 0 {
                        sc = ascii_character(extra_buf[0]);
                        extra_pos = 1;
                        extra_len = tlen;
                    } else {
                        sc = 0;
                    }
                    highlight = retired::HLF_0;
                } else if code == b' ' {
                    let ctx = ListSpaceContext {
                        chars: &chars,
                        bounds,
                        list,
                        leadmultispace,
                        multispace,
                    };
                    let (resolved, hl) = ctx.resolve(idx, spaces, &mut space_position);
                    sc = resolved;
                    highlight = hl;
                } else {
                    sc = ascii_character(code);
                }
            }
            if sc == 0 {
                break;
            }
            let mut buffer = [0u8; 32];
            let buf_len =
                crate::upcalls_l6_grid::reovim_upcall_l6g_schar_get(buffer.as_mut_ptr(), sc);
            puts_bytes(&buffer[..buf_len], highlight, false);
            col += 1;
        }
    }
    if reovim_base::editor_globals::msg_silent() == 0 {
        clear_eos();
    }
}
fn home_message(name: Option<&core::ffi::CStr>, highlight: i32) {
    let name_ptr = name.map_or(ptr::null(), |s| s.as_ptr().cast());
    // SAFETY: `name_ptr` is null or a valid NUL-terminated C string; `home_replace_save` returns an owned xmalloc'd C string.
    unsafe {
        let text = retired::home_replace_save(ptr::null_mut(), name_ptr);
        let bytes = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
        outtrans_bytes(bytes, highlight, false);
        reovim_base::allocation::ops::free(text.cast());
    }
}
export!(reovim_msg_prt_line,(text:*const u8,list:bool)->(), {
    print_line_bytes(core::ffi::CStr::from_ptr(text.cast()).to_bytes(), list);
});
export!(reovim_msg_home_replace,(name:*const u8)->(), {
    let name_cstr = (!name.is_null()).then(|| core::ffi::CStr::from_ptr(name.cast()));
    home_message(name_cstr, 0);
});
export!(reovim_msg_home_replace_hl,(name:*const u8,highlight:i32)->(), {
    let name_cstr = (!name.is_null()).then(|| core::ffi::CStr::from_ptr(name.cast()));
    home_message(name_cstr, highlight);
});

fn abort_formatted() {
    if retired::ABORT_INTERNAL {
        put_character(10, 0);
        host::ui_flush();
        std::process::abort();
    }
}
fn schedule_error(multiple: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let text = crate::allocation::reovim_xstrdup(host::io_buffer());
        retired::reovim_message_schedule(text, multiple);
    }
}
export!(reovim_smsg,(highlight:i32)->i32, {i32::from(message_cstr(core::ffi::CStr::from_ptr(host::io_buffer().cast()),highlight,false,false))});
export!(reovim_smsg_keep,(highlight:i32)->i32, {i32::from(message_cstr(core::ffi::CStr::from_ptr(host::io_buffer().cast()),highlight,true,false))});
export!(reovim_swmsg,(highlight:bool)->(), {warning_cstr(core::ffi::CStr::from_ptr(host::io_buffer().cast()),highlight,true)});
export!(reovim_semsg,()->bool, {error_cstr(core::ffi::CStr::from_ptr(host::error_buffer().cast()),Some(c"emsg"),host::error_highlight(),false)});
export!(reovim_semsgv,()->bool, {error_cstr(core::ffi::CStr::from_ptr(host::error_buffer().cast()),Some(c"emsg"),host::error_highlight(),false)});
export!(reovim_semsg_multiline,(kind:*const u8)->bool, {
    let text = core::ffi::CStr::from_ptr(host::multiline_buffer().cast());
    let kind_cstr = (!kind.is_null()).then(|| core::ffi::CStr::from_ptr(kind.cast()));
    error_cstr(text, kind_cstr, host::error_highlight(), true)
});
export!(reovim_siemsg,()->(), {error_cstr(core::ffi::CStr::from_ptr(host::error_buffer().cast()),Some(c"emsg"),host::error_highlight(),false);abort_formatted();});
export!(safe reovim_msg_schedule_semsg,()->(), {schedule_error(false)});
export!(safe reovim_msg_schedule_semsg_multiline,()->(), {schedule_error(true)});

pub unsafe fn typed_error(format: *const u8, text: *const u8, internal: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        typed_error_value(
            format,
            crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: text.cast_mut(),
                },
            },
            internal,
        )
    }
}
pub unsafe fn typed_error_value(format: *const u8, value: crate::value::Value, internal: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        if error_not_now() {
            return;
        }
        let mut args = [
            value,
            crate::value::Value {
                kind: 0,
                lock: 0,
                data: crate::value::Payload { number: 0 },
            },
        ];
        crate::format::output::vsnprintf_values(
            host::error_buffer(),
            host::io_capacity(),
            format,
            args.as_mut_ptr(),
            crate::format::output::UnusedArgs::Ignore,
        );
        error_cstr(
            core::ffi::CStr::from_ptr(host::error_buffer().cast()),
            Some(c"emsg"),
            host::error_highlight(),
            false,
        );
        if internal {
            abort_formatted();
        }
    }
}

fn format_more_lines_message(
    n: i32,
    interrupted: bool,
    buf: &mut [u8; retired::MSG_BUF_LEN],
) -> usize {
    let count = n.wrapping_abs();
    let label = match (n > 0, count == 1) {
        (true, true) => "more line",
        (true, false) => "more lines",
        (false, true) => "line less",
        (false, false) => "fewer lines",
    };
    let suffix = if interrupted { " (Interrupted)" } else { "" };
    format_into_stack_buf(buf, format_args!("{count} {label}{suffix}"))
}

fn more_lines(n: i32) {
    let active = is_messaging();
    if reovim_base::editor_globals::global_busy() != 0
        || !active
        || (has_keep_msg() && !host::kept_more().load(core::sync::atomic::Ordering::Relaxed))
    {
        return;
    }
    let count = n.wrapping_abs();
    if i64::from(count) <= host::report_val() {
        return;
    }
    let mut buf = [0u8; retired::MSG_BUF_LEN];
    let len = format_more_lines_message(n, reovim_base::editor_globals::got_int(), &mut buf);
    let text = core::ffi::CStr::from_bytes_until_nul(&buf[..=len]).unwrap_or(c"");
    if message_cstr(text, 0, false, false) {
        keep_message_bytes(Some(text.to_bytes()), 0);
        host::kept_more().store(true, core::sync::atomic::Ordering::Relaxed);
    }
}
/// Safe Rust `msg_progress`: records `buf` in history when requested, truncates in place if
/// `trunc`, emits the progress echo + UI flush, and returns the displayed `CStr` slice.
pub fn msg_progress_buf<'a>(
    buf: &'a mut [u8],
    id: &core::ffi::CStr,
    status: &core::ffi::CStr,
    highlight: i32,
    history: bool,
    trunc: bool,
) -> &'a core::ffi::CStr {
    let text_len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    if history && (!trunc || host::ui_ext_messages()) {
        add_history_bytes(&buf[..text_len], 0);
    }
    let offset = if trunc {
        may_truncate_bytes(false, &mut buf[..text_len])
    } else {
        0
    };
    let cstr = core::ffi::CStr::from_bytes_until_nul(&buf[offset..]).unwrap_or(c"");
    let text_bytes = cstr.to_bytes();
    let mut chunk = [
        string_object(ApiString {
            data: if text_bytes.is_empty() {
                ptr::null_mut()
            } else {
                text_bytes.as_ptr().cast_mut()
            },
            size: text_bytes.len(),
        }),
        integer(i64::from(highlight)),
    ];
    let mut chunks = [array_object(crate::script::api_object::ApiArray {
        size: 2,
        capacity: 2,
        items: chunk.as_mut_ptr(),
    })];
    // SAFETY: `chunks`, `id`, and `status` are live for the synchronous echo call.
    unsafe {
        retired::reovim_api_indirect_reovim_message_echo(
            crate::script::api_object::ApiArray {
                size: 1,
                capacity: 1,
                items: chunks.as_mut_ptr(),
            },
            id.as_ptr().cast(),
            status.as_ptr().cast(),
        );
    }
    host::ui_flush();
    cstr
}

/// Assembles the `Progress` autocmd `v:event` key-value pairs and optional source C string.
fn build_progress_pairs(
    id: crate::script::api_object::ApiObject,
    messages: crate::script::api_object::ApiArray,
    data: Option<&MessageData>,
) -> ([crate::script::api_object::ApiPair; 7], usize, *const u8) {
    let empty_pair = crate::script::api_object::ApiPair {
        key: api_string_cstr(c""),
        value: nil_object(),
    };
    let mut pairs = [empty_pair; 7];
    pairs[0] = crate::script::api_object::ApiPair {
        key: api_string_cstr(c"id"),
        value: id,
    };
    pairs[1] = crate::script::api_object::ApiPair {
        key: api_string_cstr(c"text"),
        value: array_object(messages),
    };
    let Some(d) = data else {
        return (pairs, 2, c"".as_ptr().cast());
    };
    let extra = [
        (c"percent", integer(d.percent)),
        (c"source", string_object(d.source)),
        (c"status", string_object(d.status)),
        (c"title", string_object(d.title)),
        (c"data", dict_object(d.data)),
    ];
    for (i, (key, value)) in extra.into_iter().enumerate() {
        pairs[i + 2] = crate::script::api_object::ApiPair {
            key: api_string_cstr(key),
            value,
        };
    }
    let source = if d.source.size > 0 {
        d.source.data.cast_const()
    } else {
        c"".as_ptr().cast()
    };
    (pairs, 7, source)
}

fn progress_autocmd(
    id: crate::script::api_object::ApiObject,
    chunks: &[Chunk],
    data: Option<&MessageData>,
) {
    if !retired::reovim_message_has_progress() {
        return;
    }
    let mut message_objs: Vec<crate::script::api_object::ApiObject> = chunks
        .iter()
        .map(|chunk| string_object(chunk.text))
        .collect();
    let messages = crate::script::api_object::ApiArray {
        size: message_objs.len(),
        capacity: message_objs.capacity(),
        items: message_objs.as_mut_ptr(),
    };
    let (mut pairs, size, source) = build_progress_pairs(id, messages, data);
    let mut event = dict_object(crate::script::api_object::ApiDict {
        size,
        capacity: pairs.len(),
        items: pairs.as_mut_ptr(),
    });
    // SAFETY: `source` and `event` borrow live stack/slice data for the synchronous autocmd call.
    unsafe {
        retired::reovim_message_progress_event(source, &mut event);
    }
}
/// Pure Safe Rust formatter for `"E354: Invalid register name: '<name>'\0"`.
fn format_invreg_error(name: &[u8], out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let mut pos = 0usize;
    for part in [
        b"E354: Invalid register name: '".as_slice(),
        name,
        b"'".as_slice(),
    ] {
        let take = part.len().min(cap - pos);
        out[pos..pos + take].copy_from_slice(&part[..take]);
        pos += take;
    }
    out[pos] = 0;
    pos
}

fn emsg_invreg(name: i32) {
    let mut trans = [0u8; 16];
    let tlen = translated_copy(name, false, &mut trans);
    let mut buf = [0u8; retired::IOSIZE];
    let len = format_invreg_error(&trans[..tlen], &mut buf);
    let cstr = core::ffi::CStr::from_bytes_until_nul(&buf[..=len]).unwrap_or(c"");
    error_cstr(cstr, Some(c"emsg"), host::error_highlight(), false);
}

export!(safe reovim_emsg_invreg,(name:i32)->(), {emsg_invreg(name)});
export!(reovim_internal_error,(where_:*const u8)->(), {typed_error(reovim_base::errors::E_INTERN2.as_ptr().cast(),where_,true)});
export!(safe reovim_msgmore,(n:i32)->(), {more_lines(n)});
export!(reovim_msg_progress,(text:*mut u8,id:*const u8,status:*const u8,highlight:i32,history:bool,trunc:bool)->*mut u8, {let len=crate::garray::string_len(text);let buf=core::slice::from_raw_parts_mut(text,len+1);let id_cstr=core::ffi::CStr::from_ptr(id.cast());let status_cstr=core::ffi::CStr::from_ptr(status.cast());msg_progress_buf(buf,id_cstr,status_cstr,highlight,history,trunc).as_ptr().cast_mut().cast()});
export!(reovim_do_autocmd_progress,(id:crate::script::api_object::ApiObject,message:Highlighted,data:*mut MessageData)->(), {
    progress_autocmd(id, highlighted_chunks(&message), data.as_ref());
});

pub unsafe fn schedule_typed(format: *const u8, args: *mut crate::value::Value, multiple: bool) {
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        crate::format::output::vsnprintf_values(
            host::io_buffer(),
            host::io_capacity(),
            format,
            args,
            crate::format::output::UnusedArgs::Ignore,
        );
        schedule_error(multiple);
    }
}

// The fixed "%s" scheduling bridge only copies bytes into IOSIZE before queueing.
// Preserve its truncation and owned queue payload without mutating global `IObuff`.
pub unsafe fn schedule_text(text: *const u8, multiple: bool) {
    // SAFETY: Caller passes a valid NUL-terminated `text` C string.
    let bytes = unsafe { core::ffi::CStr::from_ptr(text.cast()).to_bytes() };
    schedule_bytes(bytes, multiple);
}

pub mod host {
    pub use super::retired::host_fns::*;

    #[inline]
    pub(super) fn read_global<T: Copy>(slot: *const T) -> T {
        // SAFETY: Main-thread editor global scalar slot is initialized for the lifetime of the process.
        unsafe { *slot }
    }

    #[inline]
    pub(super) fn write_global<T: Copy>(slot: *mut T, value: T) {
        // SAFETY: Main-thread editor global scalar slot is exclusively accessed on the main thread.
        unsafe { *slot = value }
    }

    #[inline]
    pub(super) fn ui_count_val() -> usize {
        read_global(ui_count())
    }

    #[inline]
    pub(super) fn ui_ext_messages() -> bool {
        read_global(ui_ext().wrapping_add(4))
    }

    #[inline]
    pub(super) fn ui_ext_multigrid() -> bool {
        read_global(ui_ext().wrapping_add(6))
    }

    #[inline]
    pub(super) fn command_height_val() -> i64 {
        reovim_base::option_values::CMDHEIGHT.get()
    }

    #[inline]
    pub(super) fn rows_val() -> i32 {
        read_global(rows())
    }

    #[inline]
    pub(super) fn columns_val() -> i32 {
        read_global(columns())
    }

    #[inline]
    pub(super) fn wait_return_val() -> bool {
        reovim_base::editor_globals::need_wait_return()
    }

    #[inline]
    pub(super) fn state_val() -> i32 {
        read_global(state())
    }

    #[inline]
    pub(super) fn set_state(value: i32) {
        write_global(state(), value);
    }

    #[inline]
    pub(super) fn set_wait_return(value: bool) {
        reovim_base::editor_globals::set_need_wait_return(value);
    }

    #[inline]
    pub(super) fn resize_events_ptr() -> *mut core::ffi::c_void {
        read_global(resize_events())
    }

    #[inline]
    pub(super) fn default_grid_ptr() -> *mut crate::value::abi_types::ScreenGrid {
        default_grid().cast_mut()
    }

    #[inline]
    pub(super) fn no_mapping_add(delta: i32) {
        let slot = crate::startup::globals_retired::no_mapping
            .get()
            .cast::<i32>();
        write_global(slot, read_global(slot) + delta);
    }

    #[inline]
    pub(super) fn scriptout_ptr() -> *mut core::ffi::c_void {
        read_global(
            crate::startup::globals_retired::scriptout
                .get()
                .cast_const()
                .cast::<*mut core::ffi::c_void>(),
        )
    }

    #[inline]
    pub(super) fn set_scriptout_ptr(ptr: *mut core::ffi::c_void) {
        write_global(
            crate::startup::globals_retired::scriptout
                .get()
                .cast::<*mut core::ffi::c_void>(),
            ptr,
        );
    }

    #[inline]
    pub(super) fn report_val() -> i64 {
        reovim_base::option_values::REPORT.get()
    }

    #[inline]
    pub(super) fn verbose_level_val() -> i64 {
        reovim_base::option_values::VERBOSE.get()
    }

    #[inline]
    pub(super) fn filter_force_val() -> bool {
        read_global(filter_force())
    }

    #[inline]
    pub(super) fn arabic_bidi_active() -> bool {
        reovim_base::live_state::arabic_shaping()
    }

    #[inline]
    pub(super) fn display_uhex() -> bool {
        reovim_base::editor_globals::DY_FLAGS.intersects(crate::unicode::DY_FLAG_UHEX)
    }

    #[inline]
    pub(super) fn has_redirect_file() -> bool {
        !read_global(redirect_file()).is_null()
    }

    #[inline]
    pub(super) fn has_capture() -> bool {
        !read_global(capture()).is_null()
    }

    #[inline]
    pub(super) fn has_verbose_file() -> bool {
        let ptr = read_global(verbose_file());
        !ptr.is_null() && read_global(ptr) != 0
    }

    #[inline]
    pub(super) fn default_hl_at(idx: i32) -> i32 {
        read_global(read_global(default_hl()).wrapping_add(idx as usize))
    }

    #[inline]
    pub(super) fn default_hl_msg() -> i32 {
        default_hl_at(super::retired::HLF_MSG)
    }

    #[inline]
    fn grid_ref(
        grid: *const crate::value::abi_types::ScreenGrid,
    ) -> Option<&'static crate::value::abi_types::ScreenGrid> {
        // SAFETY: Main-thread `ScreenGrid*` global is null or valid for the call lifetime.
        unsafe { grid.as_ref() }
    }

    #[inline]
    pub(super) fn default_grid_has_chars() -> bool {
        grid_ref(default_grid()).is_some_and(|g| !g.chars.is_null())
    }

    #[inline]
    pub(super) fn message_grid_ref() -> Option<&'static crate::value::abi_types::ScreenGrid> {
        grid_ref(message_grid())
    }

    #[inline]
    pub(super) fn message_grid_has_chars() -> bool {
        message_grid_ref().is_some_and(|g| !g.chars.is_null())
    }

    #[inline]
    pub(super) fn grid_clear(start_row: i32, end_row: i32, start_col: i32, end_col: i32) {
        // SAFETY: Main-thread message `GridView` and L6 grid clear upcall uphold Neovim invariants.
        unsafe {
            crate::upcalls_l6_grid::reovim_upcall_l6g_grid_clear(
                view(),
                start_row,
                end_row,
                start_col,
                end_col,
                super::grid_highlight(),
            );
        }
    }

    #[inline]
    pub(super) fn with_atomic_cstr<R>(
        slot: &core::sync::atomic::AtomicPtr<u8>,
        f: impl FnOnce(Option<&core::ffi::CStr>) -> R,
    ) -> R {
        let ptr = slot
            .load(core::sync::atomic::Ordering::Relaxed)
            .cast_const();
        // SAFETY: `slot` holds null or a valid NUL-terminated C string pointer for the synchronous call.
        let cstr = unsafe { (!ptr.is_null()).then(|| core::ffi::CStr::from_ptr(ptr.cast())) };
        f(cstr)
    }

    #[inline]
    pub(super) fn set_view_row(row: i32) {
        // SAFETY: `view()` is a live main-thread `GridView*`.
        unsafe {
            (*view()).row = row;
        }
    }

    #[inline]
    pub(super) fn message_grid_pending_comp_index_update() -> bool {
        message_grid_ref().is_some_and(|g| !g.chars.is_null() && g.pending_comp_index_update)
    }

    #[inline]
    pub(super) fn shortmess(flag: i32) -> bool {
        // SAFETY: Main-thread options lookup for `shortmess` flag.
        unsafe { crate::options::reovim_shortmess(flag) }
    }

    #[inline]
    fn chartab() -> &'static [u8; 256] {
        // SAFETY: `reovim_upcall_l4e_t_chartab()` returns the live 256-byte `g_chartab` table.
        unsafe { &*crate::upcalls_l4_eval::reovim_upcall_l4e_t_chartab().cast::<[u8; 256]>() }
    }

    #[inline]
    pub(super) fn isprint(code: i32) -> bool {
        crate::unicode::isprint_with_chartab(code, chartab())
    }

    #[inline]
    pub(super) fn syn_id2attr(highlight: i32) -> i32 {
        if highlight == 0 {
            return 0;
        }
        // SAFETY: Main-thread highlight lookup upcall (`hg_syn_id2attr`).
        unsafe { crate::upcalls_l4_display::reovim_upcall_l4d_hg_syn_id2attr(highlight) }
    }

    #[inline]
    pub(super) fn chartab_byte(b: u8) -> u8 {
        chartab()[b as usize]
    }

    #[inline]
    pub(super) fn char2cells(code: i32) -> i32 {
        // SAFETY: Main-thread width options and Unicode property callback uphold `reovim_utf_char2cells` invariants.
        unsafe {
            let widths = crate::value::mbyte::retired::reovim_width_options();
            crate::unicode::reovim_utf_char2cells(
                code,
                &widths,
                crate::options::host::unicode_property(),
            )
        }
    }

    #[inline]
    pub(super) fn beep(kind: u32) {
        // SAFETY: Main-thread UI beep upcall.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_vim_beep(kind) };
    }

    #[inline]
    pub(crate) fn ui_flush() {
        // SAFETY: Main-thread UI flush upcall.
        unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_flush() };
    }

    #[inline]
    pub(super) fn v_set_cstr(index: i32, text: &core::ffi::CStr) {
        // SAFETY: `text` is a valid NUL-terminated C string on the editor main thread.
        unsafe {
            crate::upcalls_l4_eval::reovim_upcall_l4e_v_set_str(index, text.as_ptr().cast(), -1);
        }
    }

    #[inline]
    pub(super) fn debug_option_contains(needle: u8) -> bool {
        let mut ptr = read_global(debug_option());
        if ptr.is_null() {
            return false;
        }
        loop {
            let b = read_global(ptr);
            if b == 0 {
                return false;
            }
            if b == needle {
                return true;
            }
            ptr = ptr.wrapping_add(1);
        }
    }

    #[inline]
    pub(super) fn ui_msg_show(
        kind: super::ApiString,
        content: crate::script::api_object::ApiArray,
        replace_last: bool,
        history: bool,
        append: bool,
        msg_id: crate::script::api_object::ApiObject,
        trigger: super::ApiString,
    ) {
        // SAFETY: Main-thread UI callback with caller-validated `ApiString` and `ApiArray` views.
        unsafe {
            super::retired::ui_call_msg_show(
                kind,
                content,
                replace_last,
                history,
                append,
                msg_id,
                trigger,
            );
        }
    }

    #[inline]
    pub(crate) fn mouse_position() {
        // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
        unsafe {
            let _ = crate::upcalls_l5_cursor::reovim_upcall_l5c_jump_to_mouse(
                8,
                core::ptr::null_mut(),
                0,
            );
        }
    }
}

/// Copies literal message bytes into `dst` as a NUL-terminated string,
/// truncating to `dst.len() - 1` without interpreting any `%` format specifiers.
pub fn copy_fixed_message(dst: &mut [u8], text: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let len = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    let copied = len.min(dst.len() - 1);
    dst[..copied].copy_from_slice(&text[..copied]);
    dst[copied] = 0;
    copied
}

pub enum FormatArg {
    Str(*const u8),
    Signed(i64),
    Unsigned(u64),
    Float(f64),
}

pub unsafe fn format_values(
    dst: *mut u8,
    capacity: usize,
    format: *const u8,
    args: &[FormatArg],
) -> i32 {
    debug_assert!(args.len() < 8);
    let mut values = [crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }; 8];
    for (slot, arg) in values.iter_mut().zip(args) {
        *slot = match *arg {
            FormatArg::Str(text) => crate::value::Value {
                kind: 2,
                lock: 0,
                data: crate::value::Payload {
                    string: if text.is_null() {
                        c"[NULL]".as_ptr().cast_mut().cast()
                    } else {
                        text.cast_mut()
                    },
                },
            },
            FormatArg::Signed(number) => crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload { number },
            },
            FormatArg::Unsigned(number) => crate::value::Value {
                kind: 1,
                lock: 0,
                data: crate::value::Payload {
                    number: number as i64,
                },
            },
            FormatArg::Float(number) => crate::value::Value {
                kind: 6,
                lock: 0,
                data: crate::value::Payload { float: number },
            },
        };
    }
    // SAFETY: `format` is a NUL-terminated format string, as every caller passes.
    let format_bytes = unsafe { core::ffi::CStr::from_ptr(format.cast()) }.to_bytes();
    for index in null_string_star_precisions(format_bytes, args) {
        values[index].data = crate::value::Payload { number: 6 };
    }
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        crate::format::output::vsnprintf_values(
            dst,
            capacity,
            format,
            values.as_mut_ptr(),
            crate::format::output::UnusedArgs::Ignore,
        )
    }
}

/// Argument indexes of `*` precisions that belong to a `%.*s` whose string argument is NULL.
///
/// C's `vim_vsnprintf` prints the whole `"[NULL]"` for a NULL `%s` whatever the precision
/// (`strings.c`: `str_arg_l = 6`). `format_values` substitutes the text up front, so the
/// precision argument has to be widened to keep it from truncating the substitute.
/// Positional (`%1$s`) formats are left alone; no internal message with a NULL string uses them.
fn null_string_star_precisions(format: &[u8], args: &[FormatArg]) -> impl Iterator<Item = usize> {
    let mut found = [usize::MAX; 8];
    let mut count = 0;
    let mut arg = 0;
    let mut i = 0;
    while i < format.len() {
        if format[i] != b'%' {
            i += 1;
            continue;
        }
        i += 1;
        let mut precision_arg = None;
        while i < format.len() && matches!(format[i], b'-' | b'+' | b' ' | b'#' | b'0') {
            i += 1;
        }
        if i < format.len() && format[i] == b'*' {
            arg += 1;
            i += 1;
        }
        while i < format.len() && format[i].is_ascii_digit() {
            i += 1;
        }
        if i < format.len() && format[i] == b'$' {
            return found.into_iter().take(0);
        }
        if i < format.len() && format[i] == b'.' {
            i += 1;
            if i < format.len() && format[i] == b'*' {
                precision_arg = Some(arg);
                arg += 1;
                i += 1;
            }
            while i < format.len() && format[i].is_ascii_digit() {
                i += 1;
            }
        }
        while i < format.len() && matches!(format[i], b'h' | b'l' | b'L' | b'z' | b'j' | b't') {
            i += 1;
        }
        let Some(&spec) = format.get(i) else { break };
        i += 1;
        if spec == b'%' {
            continue;
        }
        if matches!(spec, b's' | b'S')
            && let (Some(precision), Some(FormatArg::Str(text))) = (precision_arg, args.get(arg))
            && text.is_null()
            && count < found.len()
        {
            found[count] = precision;
            count += 1;
        }
        arg += 1;
    }
    found.into_iter().take(count)
}

pub unsafe fn copy_bytes_to_buf(dst: *mut u8, capacity: usize, text: &[u8]) -> usize {
    if capacity == 0 || dst.is_null() {
        return 0;
    }
    // SAFETY: Caller guarantees pointer is non-null and valid for the given capacity.
    let slice = unsafe { core::slice::from_raw_parts_mut(dst, capacity) };
    copy_fixed_message(slice, text)
}

/// Appends `text` (stopping at the first NUL) onto the existing NUL-terminated string in `dst`.
pub fn append_fixed_message(dst: &mut [u8], text: &[u8]) -> usize {
    if dst.is_empty() {
        return 0;
    }
    let len = dst.iter().position(|&b| b == 0).unwrap_or(dst.len());
    if len >= dst.len() {
        return 0;
    }
    copy_fixed_message(&mut dst[len..], text)
}

pub use self::format_values as format_to_buf;

pub unsafe fn format_to_buf_safelen(
    dst: *mut u8,
    capacity: usize,
    format: *const u8,
    args: &[FormatArg],
) -> usize {
    if capacity == 0 {
        return 0;
    }
    // SAFETY: Caller guarantees `dst` is writable for `capacity` bytes and `format` is a valid C string.
    let (printed, dst_slice) = unsafe {
        (
            format_values(dst, capacity, format, args),
            core::slice::from_raw_parts_mut(dst, capacity),
        )
    };
    if printed < 0 {
        dst_slice[0] = 0;
        0
    } else {
        (printed as usize).min(capacity - 1)
    }
}

pub use reovim_emsg as emsg;
pub use reovim_msg_putchar as msg_putchar;

#[inline]
fn copy_into_stack_buf<const N: usize>(text: &[u8]) -> [u8; N] {
    let mut buf = [0u8; N];
    let _ = copy_fixed_message(&mut buf, text);
    buf
}

#[inline]
fn truncated_message_slice(text: &[u8], max_cap: usize) -> &[u8] {
    let nul_pos = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    &text[..nul_pos.min(max_cap.saturating_sub(1))]
}

/// Like [`emsg_cstr`] for text built from the user's own bytes, cut where a formatted message is.
pub fn emsg_bytes(text: &[u8]) -> bool {
    let buf = copy_into_stack_buf::<{ retired::IOSIZE }>(text);
    emsg_cstr(core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c""))
}

pub unsafe fn semsg_bytes(text: &[u8]) -> bool {
    if error_not_now() {
        return true;
    }
    let buf = copy_into_stack_buf::<{ retired::IOSIZE }>(text);
    let cstr = core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c"");
    error_cstr(cstr, Some(c"emsg"), host::error_highlight(), false)
}

pub unsafe fn siemsg_bytes(text: &[u8]) {
    if error_not_now() {
        return;
    }
    let buf = copy_into_stack_buf::<{ retired::IOSIZE }>(text);
    let cstr = core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c"");
    error_cstr(cstr, Some(c"emsg"), host::error_highlight(), false);
    abort_formatted();
}

pub fn smsg_bytes(highlight: i32, text: &[u8]) -> i32 {
    let buf = copy_into_stack_buf::<{ retired::IOSIZE }>(text);
    let cstr = core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c"");
    i32::from(message_cstr(cstr, highlight, false, false))
}

pub(crate) unsafe fn smsg_keep_bytes(highlight: i32, text: &[u8]) -> i32 {
    let buf = copy_into_stack_buf::<{ retired::IOSIZE }>(text);
    let cstr = core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c"");
    i32::from(message_cstr(cstr, highlight, true, false))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostScratchBuffer {
    Io,
    Error,
    Multiline,
}

impl HostScratchBuffer {
    #[inline]
    fn as_raw(self) -> (*mut u8, usize) {
        match self {
            Self::Io => (host::io_buffer(), host::io_capacity()),
            Self::Error => (host::error_buffer(), host::io_capacity()),
            Self::Multiline => (host::multiline_buffer(), host::multiline_capacity()),
        }
    }
}

unsafe fn with_formatted_host_cstr<R>(
    target: HostScratchBuffer,
    format: *const u8,
    args: &[FormatArg],
    f: impl FnOnce(&core::ffi::CStr) -> R,
) -> R {
    let (buf, capacity) = target.as_raw();
    // SAFETY: `buf` is a main-thread static scratch buffer of `capacity` bytes; `format_values` NUL-terminates it.
    let cstr = unsafe {
        format_values(buf, capacity, format, args);
        core::ffi::CStr::from_ptr(buf.cast())
    };
    f(cstr)
}

pub unsafe fn semsg_fmt(format: *const u8, args: &[FormatArg]) -> bool {
    if error_not_now() {
        return true;
    }
    // SAFETY: Caller passes valid `format` and `args`; `HostScratchBuffer::Error` has `io_capacity` bytes.
    unsafe {
        with_formatted_host_cstr(HostScratchBuffer::Error, format, args, |text| {
            error_cstr(text, Some(c"emsg"), host::error_highlight(), false)
        })
    }
}

pub unsafe fn smsg_fmt(highlight: i32, format: *const u8, args: &[FormatArg]) -> i32 {
    // SAFETY: Caller passes valid `format` and `args`; `HostScratchBuffer::Io` has `io_capacity` bytes.
    unsafe {
        with_formatted_host_cstr(HostScratchBuffer::Io, format, args, |text| {
            i32::from(message_cstr(text, highlight, false, false))
        })
    }
}

pub unsafe fn semsg_multiline_bytes(kind: *const u8, text: &[u8]) -> bool {
    if error_not_now() {
        return true;
    }
    let slice = truncated_message_slice(text, host::multiline_capacity());
    let mut buf = Vec::with_capacity(slice.len() + 1);
    buf.extend_from_slice(slice);
    buf.push(0);
    let text_cstr = core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c"");
    // SAFETY: Caller passes a valid NUL-terminated `kind` C string (or null).
    let kind_cstr = unsafe { (!kind.is_null()).then(|| core::ffi::CStr::from_ptr(kind.cast())) };
    error_cstr(text_cstr, kind_cstr, host::error_highlight(), true)
}

pub unsafe fn semsg_multiline_fmt(kind: *const u8, format: *const u8, args: &[FormatArg]) -> bool {
    if error_not_now() {
        return true;
    }
    // SAFETY: Main-thread message subsystem state and caller-supplied FFI pointers uphold Neovim invariants.
    unsafe {
        let kind_cstr = (!kind.is_null()).then(|| core::ffi::CStr::from_ptr(kind.cast()));
        with_formatted_host_cstr(HostScratchBuffer::Multiline, format, args, |text| {
            error_cstr(text, kind_cstr, host::error_highlight(), true)
        })
    }
}

#[allow(dead_code)]
pub(crate) fn swmsg_bytes(highlight: bool, text: &[u8]) {
    let buf = copy_into_stack_buf::<{ retired::IOSIZE }>(text);
    let cstr = core::ffi::CStr::from_bytes_until_nul(&buf).unwrap_or(c"");
    warning_cstr(cstr, highlight, true);
}

fn schedule_bytes(text: &[u8], multiple: bool) {
    let slice = truncated_message_slice(text, retired::IOSIZE);
    let owned = alloc_c_cstr(slice);
    // SAFETY: Main-thread message subsystem state and heap-duplicated NUL-terminated payload uphold Neovim invariants.
    unsafe {
        retired::reovim_message_schedule(owned, multiple);
    }
}

pub(crate) fn msg_schedule_semsg_bytes(text: &[u8]) {
    schedule_bytes(text, false);
}

#[allow(dead_code)]
pub(crate) fn msg_schedule_semsg_multiline_bytes(text: &[u8]) {
    schedule_bytes(text, true);
}

/// Zero-allocation stack formatter for OOM and small fixed-buffer messages.
/// Truncates cleanly at `N - 1` bytes, stops at any embedded NUL, and always NUL-terminates.
pub fn format_into_stack_buf<const N: usize>(
    buf: &mut [u8; N],
    args: core::fmt::Arguments<'_>,
) -> usize {
    struct Writer<'a> {
        buf: &'a mut [u8],
        len: usize,
    }
    impl core::fmt::Write for Writer<'_> {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            let max = self.buf.len().saturating_sub(1);
            let avail = max.saturating_sub(self.len);
            if avail == 0 {
                return Ok(());
            }
            let bytes = s.as_bytes();
            let nul = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            let take = nul.min(avail);
            self.buf[self.len..self.len + take].copy_from_slice(&bytes[..take]);
            self.len += take;
            Ok(())
        }
    }
    if N == 0 {
        return 0;
    }
    let mut w = Writer { buf, len: 0 };
    let _ = core::fmt::Write::write_fmt(&mut w, args);
    let written = w.len;
    buf[written] = 0;
    written
}

// Phase 5 Final-3 Retirement Readiness (`src/nvim/message.c`, 107 exported symbols):
// - 95 non-variadic functions: 100% implemented above as `reovim_*` exports.
// - 8 variadic functions (`smsg`, `smsg_keep`, `swmsg`, `semsg`, `semsg_multiline`,
//   `siemsg`, `msg_schedule_semsg`, `msg_schedule_semsg_multiline`): all 8 now have
//   non-variadic Rust equivalents (`smsg_bytes`/`smsg_fmt`, `smsg_keep_bytes`,
//   `swmsg_bytes`, `semsg_bytes`/`semsg_fmt`, `semsg_multiline_bytes`, `siemsg_bytes`,
//   `msg_schedule_semsg_bytes`, `msg_schedule_semsg_multiline_bytes`).
// - 1 exported data symbol: `msg_hist_last` (move to `message/retired.rs` on C removal).
// - 1 host table: `reovim_message_core_host` (move to `message/retired.rs` on C removal).
// - 1 internal helper (`reovim_semsgv`): drop with `message.c`.

/// Pure Safe Rust formatter for `"Error in <name>:\0"`.
fn format_error_in_name(name: &[u8], out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let mut pos = 0usize;
    for part in [b"Error in ".as_slice(), name, b":".as_slice()] {
        let n = part.len().min(cap - pos);
        out[pos..pos + n].copy_from_slice(&part[..n]);
        pos += n;
    }
    out[pos] = 0;
    pos
}

/// Pure Safe Rust formatter for `"line %4d:\0"`.
fn format_error_line_num(line: i32, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let mut cursor = std::io::Cursor::new(&mut out[..cap]);
    let _ = std::io::Write::write_fmt(&mut cursor, format_args!("line {line:>4}:"));
    let pos = (cursor.position() as usize).min(cap);
    out[pos] = 0;
    pos
}

/// Pure Safe Rust formatter for `"%3ld%% \0"`.
fn format_progress_percent(percent: i64, out: &mut [u8; 10]) -> usize {
    let cap = out.len() - 1;
    let mut cursor = std::io::Cursor::new(&mut out[..cap]);
    let _ = std::io::Write::write_fmt(&mut cursor, format_args!("{percent:>3}% "));
    let pos = (cursor.position() as usize).min(cap);
    out[pos] = 0;
    pos
}

/// Pure Safe Rust formatter for `:confirm` text (`"<text>\0"` or `"\n<text>\n\0"`).
fn format_confirm_text(text: &[u8], ext_messages: bool, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let cap = out.len() - 1;
    let mut pos = 0usize;
    if !ext_messages && pos < cap {
        out[pos] = b'\n';
        pos += 1;
    }
    let n = text.len().min(cap - pos);
    out[pos..pos + n].copy_from_slice(&text[..n]);
    pos += n;
    if !ext_messages && pos < cap {
        out[pos] = b'\n';
        pos += 1;
    }
    out[pos] = 0;
    pos
}

/// Pure Safe Rust 1-based hotkey lookup in a `:confirm` dialog hotkey string.
fn find_dialog_hotkey(
    hotkeys: &[u8],
    target: i32,
    read_char: impl Fn(&[u8]) -> i32,
    step: impl Fn(&[u8]) -> usize,
) -> Option<i32> {
    let mut selected = 1i32;
    let mut index = 0usize;
    while index < hotkeys.len() {
        let rest = &hotkeys[index..];
        if read_char(rest) == target {
            return Some(selected);
        }
        index += step(rest).clamp(1, rest.len());
        selected += 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_msg_identity_is_storage_not_text() {
        let saved = replace_keep_msg(Some(c"written".into()));
        let kept = keep_msg().expect("kept");
        assert_eq!(kept.as_c_str(), c"written");
        assert!(!is_keep_msg(&kept), "a copy is not the kept message itself");
        KEEP_MSG.with_borrow(|k| assert!(is_keep_msg(k.as_deref().unwrap())));
        assert!(has_keep_msg());
        assert_eq!(replace_keep_msg(None).as_deref(), Some(c"written"));
        assert!(!has_keep_msg());
        replace_keep_msg(saved);
    }

    #[test]
    fn test_trim_history_newlines_and_scroll_advance() {
        assert_eq!(trim_history_newlines(b""), b"");
        assert_eq!(trim_history_newlines(b"\n\n\n"), b"");
        assert_eq!(
            trim_history_newlines(b"\n\nhello\nworld\n\n"),
            b"hello\nworld"
        );
        assert_eq!(trim_history_newlines(b"plain"), b"plain");

        assert_eq!(scroll_advance_leading_newline(3, b"\nrest"), 1);
        assert_eq!(scroll_advance_leading_newline(3, b"rest"), 0);
        assert_eq!(scroll_advance_leading_newline(3, b""), 0);
        assert_eq!(scroll_advance_leading_newline(1, b"\nrest"), 0);
    }

    #[test]
    fn test_decode_special_prefix_and_plain_ascii_slice() {
        assert_eq!(decode_special_prefix(b""), (0, 0, 0, false));
        assert_eq!(
            decode_special_prefix(b"abc"),
            (i32::from(b'a'), 0, 0, false)
        );
        assert_eq!(decode_special_prefix(&[128, 5]), (128, 0, 0, false));
        assert_eq!(decode_special_prefix(&[128, 254, 88]), (128, 0, 2, false));
        assert_eq!(
            decode_special_prefix(&[128, 255, 88]),
            (-(255 + (88 << 8)), 0, 2, true)
        );
        assert_eq!(decode_special_prefix(&[128, 252, 8]), (0, 8, 3, true));
        assert_eq!(
            decode_special_prefix(&[128, 252, 8, 128, 107, 117]),
            (-(107 + (117 << 8)), 8, 5, true)
        );

        assert!(!needs_special_key_name(
            i32::from(b'a'),
            false,
            false,
            false
        ));
        assert!(needs_special_key_name(i32::from(b' '), false, true, false));
        assert!(!needs_special_key_name(
            i32::from(b' '),
            false,
            false,
            false
        ));
        assert!(needs_special_key_name(i32::from(b'<'), false, false, true));
        assert!(needs_special_key_name(27, false, false, false));
        assert!(needs_special_key_name(i32::from(b'a'), true, false, false));

        assert!(is_plain_special_ascii_slice(b"hello world", false, false));
        assert!(!is_plain_special_ascii_slice(b"hello world", true, false));
        assert!(!is_plain_special_ascii_slice(b"<CR>", false, true));
        assert!(!is_plain_special_ascii_slice(b"a\nb", false, false));
        assert!(!is_plain_special_ascii_slice(
            &[128, 107, 117],
            false,
            false
        ));
    }

    #[test]
    fn test_message_percent_literal_not_interpreted_as_format() {
        let mut buf = [0xAAu8; 32];
        let written = copy_fixed_message(&mut buf, b"100% %s %n");
        assert_eq!(written, 10);
        assert_eq!(&buf[..=written], b"100% %s %n\0");

        let mut truncated = [0xAAu8; 7];
        let written = copy_fixed_message(&mut truncated, b"100% %s %n");
        assert_eq!(written, 6);
        assert_eq!(&truncated[..=written], b"100% %\0");

        let mut embedded_nul = [0xAAu8; 16];
        let written = copy_fixed_message(&mut embedded_nul, b"100% %s\0ignored");
        assert_eq!(written, 7);
        assert_eq!(&embedded_nul[..=written], b"100% %s\0");
    }

    #[test]
    fn test_copy_and_append_bytes_to_buf() {
        let mut buf = [0xAAu8; 16];
        let n = copy_fixed_message(&mut buf, b"hello");
        assert_eq!(n, 5);
        assert_eq!(&buf[..6], b"hello\0");

        let added = append_fixed_message(&mut buf, b" world!");
        assert_eq!(added, 7);
        assert_eq!(&buf[..13], b"hello world!\0");

        let clipped = append_fixed_message(&mut buf, b"12345");
        assert_eq!(clipped, 3);
        assert_eq!(&buf[..16], b"hello world!123\0");
    }

    #[test]
    fn test_format_into_stack_buf() {
        let mut buf = [0xAAu8; 64];
        let n = format_into_stack_buf(
            &mut buf,
            format_args!("E342: Out of memory!  (allocating {} bytes)", 4096u64),
        );
        assert_eq!(&buf[..n], b"E342: Out of memory!  (allocating 4096 bytes)");
        assert_eq!(buf[n], 0);

        let mut small = [0xAAu8; 8];
        let n = format_into_stack_buf(&mut small, format_args!("0123456789"));
        assert_eq!(n, 7);
        assert_eq!(&small, b"0123456\0");
    }

    #[test]
    fn test_message_policy_messagesopt_changed() {
        for invalid in [
            b"".as_slice(),
            b"hit-enter",
            b"history:0",
            b"history:500",
            b"wait:100",
            b"progress:c",
            b"unknown",
            b"history:-1",
            b"history:99999999999999999999999999999",
            b"wait:",
            b"progress:x",
            b"history:1,",
        ] {
            assert_eq!(
                parse_messages_policy(invalid),
                None,
                "expected invalid: {:?}",
                core::str::from_utf8(invalid)
            );
        }

        // Empty comma-separated segments are skipped by Neovim's parser.
        assert_eq!(
            parse_messages_policy(b"history:1,,hit-enter"),
            Some(MessagesPolicy {
                flags: retired::POLICY_FLAGS[0] | retired::POLICY_FLAGS[2],
                wait: 0,
                history: 1,
                target: 0,
            })
        );

        // Valid options update all policy fields.
        assert_eq!(
            parse_messages_policy(b"hit-enter,history:3,progress:c"),
            Some(MessagesPolicy {
                flags: retired::POLICY_FLAGS[0]
                    | retired::POLICY_FLAGS[2]
                    | retired::POLICY_FLAGS[3],
                wait: 0,
                history: 3,
                target: 1,
            })
        );

        assert_eq!(
            parse_messages_policy(b"wait:100,history:50"),
            Some(MessagesPolicy {
                flags: retired::POLICY_FLAGS[1] | retired::POLICY_FLAGS[2],
                wait: 100,
                history: 50,
                target: 0,
            })
        );
    }

    #[test]
    fn test_message_dialog_alloc_hotkeys_and_text() {
        let utf8_len = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        let cases: [(&[u8], &[bool]); 6] = [
            (b"Yes\nNo", &[false, false]),
            (b"&Yes\n&No", &[true, true]),
            ("예\n아니오".as_bytes(), &[false, false]),
            ("&예\n&아니오".as_bytes(), &[true, true]),
            (b"A&&B\nCancel", &[true, false]),
            (b"A\nB\nC\nD", &[false, false, false, false]),
        ];
        for (buttons, expected_flags) in cases {
            let mut has_hotkey = [false; 30];
            let (btn_len, hk_len) = measure_dialog_buttons(buttons, &mut has_hotkey, 6, utf8_len);
            assert!(btn_len > 0);
            assert!(hk_len > 0);
            assert_eq!(&has_hotkey[..expected_flags.len()], expected_flags);

            let mut out = [0u8; 32];
            let n = format_confirm_text(b"message", false, &mut out);
            assert_eq!(&out[..n], b"\nmessage\n");
        }

        // With ext_messages enabled, no surrounding newlines.
        let mut out = [0u8; 64];
        let n = format_confirm_text("한글🙂\nother".as_bytes(), true, &mut out);
        assert_eq!(&out[..n], "한글🙂\nother".as_bytes());
    }

    #[test]
    fn test_message_trunc_string_ascii_multibyte_and_alias() {
        let ascii_cells = |s: &[u8]| if s.first() == Some(&b'\t') { 2 } else { 1 };
        let ascii_cluster = |_: &[u8]| 1;
        let ascii_head_off = |_: &[u8], _: usize| 0;

        // Empty string
        let mut out = [0x5Au8; 64];
        let plan = compute_truncate_plan(b"", 10, 64, ascii_cells, ascii_cluster, ascii_head_off);
        apply_truncate_into(b"", &mut out, plan);
        assert_eq!(out[0], 0);

        // Short string fits without ellipsis
        let plan = compute_truncate_plan(
            b"abcdef",
            20,
            64,
            ascii_cells,
            ascii_cluster,
            ascii_head_off,
        );
        apply_truncate_into(b"abcdef", &mut out, plan);
        assert_eq!(&out[..7], b"abcdef\0");

        // Long ASCII truncated with middle "..."
        let long = b"012345678901234567890123456789";
        let plan = compute_truncate_plan(long, 11, 64, ascii_cells, ascii_cluster, ascii_head_off);
        apply_truncate_into(long, &mut out, plan);
        assert_eq!(&out[..12], b"0123...6789\0");

        // In-place aliasing matches out-of-place result
        let mut aliased = [0u8; 64];
        aliased[..long.len()].copy_from_slice(long);
        let plan = compute_truncate_plan(
            &aliased[..long.len()],
            11,
            64,
            ascii_cells,
            ascii_cluster,
            ascii_head_off,
        );
        apply_truncate_in_place(&mut aliased, long.len(), plan);
        assert_eq!(&aliased[..12], b"0123...6789\0");

        // Small capacity never overflows and always NUL-terminates
        let mut tiny = [0x5Au8; 4];
        let plan = compute_truncate_plan(long, 11, 4, ascii_cells, ascii_cluster, ascii_head_off);
        apply_truncate_into(long, &mut tiny, plan);
        assert_eq!(tiny[3], 0);
    }

    #[test]
    fn truncate_prefix_offset_marks_leading_angle_bracket() {
        let mut buf = b"abcdefghij".to_vec();
        let off = super::truncate_prefix_offset(&mut buf, 5, 10, |_| 1, |_| 1);
        assert_eq!(off, 5);
        assert_eq!(&buf[off..], b"<ghij");

        let mut short = b"abc".to_vec();
        assert_eq!(
            super::truncate_prefix_offset(&mut short, 5, 3, |_| 1, |_| 1),
            0
        );
        assert_eq!(&short, b"abc");
    }

    #[test]
    fn format_i32_cstr_and_copy_special_parts_into_work() {
        let mut buf = [0xffu8; 20];
        let idx = super::format_i32_cstr(0, &mut buf);
        assert_eq!(&buf[idx..], b"0\0");
        let idx = super::format_i32_cstr(-42, &mut buf);
        assert_eq!(&buf[idx..], b"-42\0");
        let idx = super::format_i32_cstr(i32::MIN, &mut buf);
        assert_eq!(&buf[idx..], b"-2147483648\0");

        let mut out = [0xffu8; 10];
        let n = super::special_buffer_into_with(
            b"\rabc\x1b",
            &mut out,
            |c| (32..=126).contains(&c),
            |_, _| 0,
        );
        assert_eq!(&out[..n + 1], b"<CR>abc\0");

        assert_eq!(super::empty_array().size, 0);
        assert_eq!(super::integer(7).kind, 2);
    }

    #[test]
    fn dialog_button_measurement_and_hotkey_lookup_work() {
        let utf8_len = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or(1, char::len_utf8)
        };
        let utf8_char = |s: &[u8]| {
            core::str::from_utf8(s)
                .ok()
                .and_then(|t| t.chars().next())
                .map_or_else(|| i32::from(s[0]), |c| c as i32)
        };
        let mut hotkeys = [false; 30];
        let (btn_len, hk_len) =
            super::measure_dialog_buttons(b"&Yes\n&No\nCancel", &mut hotkeys, 6, utf8_len);
        assert!(hotkeys[0]);
        assert!(hotkeys[1]);
        assert!(!hotkeys[2]);
        assert_eq!(hk_len, 19);
        assert_eq!(btn_len, b"&Yes\n&No\nCancel".len() + 3 + 6 + 2);

        assert_eq!(
            super::find_dialog_hotkey(b"ync", i32::from(b'n'), utf8_char, utf8_len),
            Some(2)
        );
        assert_eq!(
            super::find_dialog_hotkey(b"ync", i32::from(b'x'), utf8_char, utf8_len),
            None
        );
    }

    #[test]
    fn safe_message_formatters_replace_snprintf() {
        let mut buf = [0xffu8; 32];
        let n = super::format_error_in_name(b"init.lua", &mut buf);
        assert_eq!(&buf[..n + 1], b"Error in init.lua:\0");

        let n = super::format_error_line_num(7, &mut buf);
        assert_eq!(&buf[..n + 1], b"line    7:\0");
        let n = super::format_error_line_num(12345, &mut buf);
        assert_eq!(&buf[..n + 1], b"line 12345:\0");

        let mut pct = [0xffu8; 10];
        let n = super::format_progress_percent(5, &mut pct);
        assert_eq!(&pct[..n + 1], b"  5% \0");
        let n = super::format_progress_percent(100, &mut pct);
        assert_eq!(&pct[..n + 1], b"100% \0");

        let n = super::format_confirm_text(b"Save?", false, &mut buf);
        assert_eq!(&buf[..n + 1], b"\nSave?\n\0");
        let n = super::format_confirm_text(b"Save?", true, &mut buf);
        assert_eq!(&buf[..n + 1], b"Save?\0");
    }

    #[test]
    fn out_special_and_coffee_helpers_work() {
        assert!(super::should_use_space_label(true, b' ', b'a'));
        assert!(super::should_use_space_label(false, b' ', 0));
        assert!(!super::should_use_space_label(false, b' ', b'a'));
        assert!(!super::should_use_space_label(true, b'x', 0));
        assert_eq!(super::special_part_highlight(2, 1, 99), 99);
        assert_eq!(super::special_part_highlight(1, 1, 99), 0);
        assert_eq!(super::special_part_highlight(2, 2, 99), 0);
        assert!(super::is_coffee_make_arg(b"coffee"));
        assert!(super::is_coffee_make_arg(b"coffee!"));
        assert!(!super::is_coffee_make_arg(b"tea"));
    }

    #[test]
    fn out_long_split_and_message_delay_helpers_work() {
        assert_eq!(super::plan_out_long_split(50, 20, false), Some(8));
        assert_eq!(super::plan_out_long_split(20, 20, false), None);
        assert_eq!(super::plan_out_long_split(50, 19, false), None);
        assert_eq!(super::plan_out_long_split(50, 20, true), None);

        assert_eq!(
            super::resolve_message_delay_ms(1000, false, false),
            Some(1000)
        );
        assert_eq!(
            super::resolve_message_delay_ms(1000, true, false),
            Some(100)
        );
        assert_eq!(super::resolve_message_delay_ms(1000, false, true), None);
        assert_eq!(super::resolve_message_delay_ms(1000, true, true), None);

        assert!(super::should_wait_return_on_end(false, true, 0, 0x08));
        assert!(!super::should_wait_return_on_end(true, true, 0, 0x08));
        assert!(!super::should_wait_return_on_end(false, false, 0, 0x08));
        assert!(!super::should_wait_return_on_end(false, true, 0x08, 0x08));
    }

    #[test]
    fn scrollback_line_navigation_clear_and_cmdline_restart_work() {
        let mut sb = super::Scrollback::default();
        assert_eq!(sb.last_line_start(), None);

        // Two chunks on line 0, one chunk on line 1.
        sb.store_bytes(b"hello ", 1, 0, false);
        sb.store_bytes(b"world", 2, 6, true);
        sb.store_bytes(b"line2", 3, 0, false);
        assert_eq!(sb.last_line_start(), Some(2));
        assert_eq!(sb.prev_line_start(2), Some(0));
        assert_eq!(sb.prev_line_start(0), None);

        let (line0, next) = sb.snapshot_line(0);
        assert_eq!(line0.len(), 2);
        assert_eq!(line0[0].text, b"hello \0");
        assert_eq!(line0[1].text, b"world\0");
        assert_eq!(next, Some(2));

        // Partial clear keeps only the last line.
        sb.clear(false);
        assert_eq!(sb.last_line_start(), Some(0));
        let (kept, next) = sb.snapshot_line(0);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].text, b"line2\0");
        assert_eq!(next, None);

        // Cmdline start finishes previous line; restart drops unfinished cmdline chunks.
        sb.start_cmdline();
        sb.store_bytes(b":echo ", 0, 0, false);
        assert_eq!(sb.chunks.len(), 2);
        sb.restart_cmdline();
        assert_eq!(sb.chunks.len(), 1);
        assert!(sb.chunks[0].eol);

        // Clear mode 3 keeps last line and strips a leading newline.
        sb.set_clear_mode(3);
        sb.store_bytes(b"\nafter", 4, 0, true);
        assert_eq!(sb.chunks.len(), 2);
        assert_eq!(sb.chunks[1].text, b"after\0");

        // Full clear empties everything.
        sb.clear(true);
        assert!(sb.chunks.is_empty());
        assert_eq!(sb.last_line_start(), None);
    }

    #[test]
    fn message_history_temporary_clear_max_and_snapshot_work() {
        let mut hist = super::MessageHistory::default();
        assert_eq!(hist.last_first_chunk_equals(b"hi"), None);

        // Push permanent and temporary entries.
        hist.take_pending_clear_temp();
        hist.push(
            vec![super::HistoryChunk::from_bytes(b"first", 1)],
            Some(b"echomsg"),
            false,
            false,
        );
        hist.push(
            vec![super::HistoryChunk::from_bytes(b"temp1", 2)],
            None,
            true,
            true,
        );
        hist.push(
            vec![super::HistoryChunk::from_bytes(b"second", 3)],
            Some(b"echoerr"),
            false,
            false,
        );
        assert_eq!(hist.non_temp_len, 2);
        assert_eq!(hist.last_first_chunk_equals(b"second"), Some(true));
        assert_eq!(hist.last_first_chunk_equals(b"other"), Some(false));

        // Normal snapshot skips temporary entries; recent snapshot includes all since last clear_temporary.
        let normal = hist.snapshot_for_command(false, 0, 0);
        assert_eq!(normal.len(), 2);
        assert_eq!(normal[0].chunks[0].bytes(), b"first");
        assert_eq!(normal[1].chunks[0].bytes(), b"second");

        let recent = hist.snapshot_for_command(true, 0, 0);
        assert_eq!(recent.len(), 3);
        assert!(recent[1].temporary);
        assert_eq!(recent[1].chunks[0].bytes(), b"temp1");

        // Address count restricts to the last N non-temporary entries.
        let tail = hist.snapshot_for_command(false, 1, 1);
        assert_eq!(tail.len(), 1);
        assert_eq!(tail[0].chunks[0].bytes(), b"second");

        // mark_clear_temporary + take_pending_clear_temp removes temp entries and advances temp_start.
        hist.mark_clear_temporary();
        hist.take_pending_clear_temp();
        assert_eq!(hist.entries.len(), 2);
        assert_eq!(hist.non_temp_len, 2);
        assert!(hist.snapshot_for_command(true, 0, 0).is_empty());

        // New entry after clear_temporary becomes the new temp_start.
        hist.push(
            vec![super::HistoryChunk::from_bytes(b"third", 4)],
            None,
            false,
            false,
        );
        let recent_after = hist.snapshot_for_command(true, 0, 0);
        assert_eq!(recent_after.len(), 1);
        assert_eq!(recent_after[0].chunks[0].bytes(), b"third");

        // set_maximum trims oldest entries while preserving temp_start index invariant.
        hist.set_maximum(2);
        assert_eq!(hist.non_temp_len, 2);
        assert_eq!(hist.entries[0].chunks[0].bytes(), b"second");
        assert_eq!(hist.entries[1].chunks[0].bytes(), b"third");
        let recent_trimmed = hist.snapshot_for_command(true, 0, 0);
        assert_eq!(recent_trimmed.len(), 1);
        assert_eq!(recent_trimmed[0].chunks[0].bytes(), b"third");

        // clear(0) empties both permanent and temporary entries.
        hist.push(
            vec![super::HistoryChunk::from_bytes(b"temp2", 5)],
            None,
            false,
            true,
        );
        hist.clear(0);
        assert!(hist.entries.is_empty());
        assert_eq!(hist.non_temp_len, 0);
        assert_eq!(hist.temp_start, 0);
    }

    #[test]
    fn source_tracker_and_confirm_dialog_formatting_work() {
        let mut tracker = super::SourceTracker::default();
        assert!(tracker.is_different_name(b"init.lua"));
        assert!(tracker.needs_line(b"init.lua", 10));
        assert!(!tracker.needs_line(b"init.lua", 0));

        tracker.set_name(Some(b"init.lua"));
        tracker.set_line(10);
        assert!(!tracker.is_different_name(b"init.lua"));
        assert!(!tracker.needs_line(b"init.lua", 10));
        assert!(tracker.needs_line(b"init.lua", 11));
        assert!(tracker.needs_line(b"other.vim", 10));

        tracker.reset();
        assert!(tracker.is_different_name(b"init.lua"));
        assert!(tracker.needs_line(b"init.lua", 10));

        // Confirm dialog formatting with default=1, explicit `&` hotkey, escaped `&&`, and implicit first-char hotkey.
        let buttons = b"&Yes\n&No\nSave &All\nA&&B\nCancel";
        let mut hotkeys_present = [false; 30];
        let _ = super::measure_dialog_buttons(buttons, &mut hotkeys_present, 6, |_| 1);
        let (formatted, hotkeys) = super::format_confirm_buttons_and_hotkeys(
            buttons,
            1,
            &hotkeys_present,
            |_| 1,
            |s, lower, out| {
                let b = s[0];
                out.push(if lower { b.to_ascii_lowercase() } else { b });
            },
        );
        assert_eq!(formatted, b"[Y]es, (N)o, Save (A)ll, A&B, (C)ancel: \0");
        assert_eq!(hotkeys, b"ynaac\0".to_vec());

        let mut confirm = super::ConfirmState::default();
        assert!(!confirm.has_text());
        assert_eq!(confirm.buttons_or_empty(), b"\0");
        confirm.set_dialog(b"Save?", false, formatted.clone());
        assert!(confirm.has_text());
        assert_eq!(confirm.text.as_deref(), Some(b"\nSave?\n\0".as_slice()));
        assert_eq!(confirm.buttons_or_empty(), formatted);
        confirm.clear_text();
        assert!(!confirm.has_text());
    }

    #[test]
    fn ext_chunk_buffer_coalesces_by_attr_and_seals_nul_terminated_chunks() {
        let mut buf = super::ExtChunkBuffer::default();
        assert!(!buf.has_pending());
        assert!(buf.take_chunks().is_empty());

        // Same attr coalesces into one pending chunk.
        buf.append(10, 3, b"hello ");
        assert!(buf.has_pending());
        buf.append(10, 3, b"world");
        // Switching attr flushes the previous chunk with trailing NUL.
        buf.append(20, 7, b"!");
        assert!(buf.has_pending());
        buf.finish_current();
        assert!(!buf.has_pending());

        // Calling finish_current with no pending chunk is a no-op.
        buf.finish_current();

        let chunks = buf.take_chunks();
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].attr, 10);
        assert_eq!(chunks[0].highlight, 3);
        assert_eq!(chunks[0].text, b"hello world\0");
        assert_eq!(chunks[1].attr, 20);
        assert_eq!(chunks[1].highlight, 7);
        assert_eq!(chunks[1].text, b"!\0");
        assert!(buf.take_chunks().is_empty());

        // Borrowed ApiArray view exposes exact lengths without allocating C heap.
        let mut seen_sizes = Vec::new();
        super::with_ext_chunks_api_array(&chunks, |arr| {
            seen_sizes.push(arr.size);
        });
        assert_eq!(seen_sizes, vec![2]);
    }

    #[test]
    fn msg_id_exists_reads_atomic_next_id_bounds() {
        use core::sync::atomic::Ordering;
        let prev = super::host::next_id().swap(5, Ordering::Relaxed);
        assert!(!super::reovim_msg_id_exists(0));
        assert!(!super::reovim_msg_id_exists(-1));
        assert!(super::reovim_msg_id_exists(1));
        assert!(super::reovim_msg_id_exists(4));
        assert!(!super::reovim_msg_id_exists(5));
        super::host::next_id().store(prev, Ordering::Relaxed);
    }

    #[test]
    fn special_accum_spills_from_stack_to_heap_preserving_bytes() {
        let mut acc = super::SpecialAccum::new();
        acc.push_slice(b"abc");
        acc.push_byte(b'!');
        assert_eq!(acc.as_slice(), b"abc!");
        assert!(acc.heap.is_none());

        let chunk = [b'x'; 260];
        acc.push_slice(&chunk);
        assert!(acc.heap.is_some());
        assert_eq!(acc.as_slice().len(), 264);
        assert_eq!(&acc.as_slice()[..4], b"abc!");
        assert!(acc.as_slice()[4..].iter().all(|&b| b == b'x'));
    }

    #[test]
    fn list_whitespace_bounds_and_space_resolution_match_vim_rules() {
        let bounds = super::ListWhitespaceBounds::compute(b"  \thello  \t", true, true);
        assert_eq!(bounds.lead_end, Some(3));
        assert_eq!(bounds.trail_start, Some(8));
        assert!(bounds.is_leading(0));
        assert!(bounds.is_leading(2));
        assert!(!bounds.is_leading(3));
        assert!(!bounds.is_trailing(7));
        assert!(bounds.is_trailing(8));
        assert!(bounds.is_trailing(10));

        // All-whitespace lines have no leading bound (matches `*lead == 0 -> null`).
        let all_ws = super::ListWhitespaceBounds::compute(b"   ", true, true);
        assert_eq!(all_ws.lead_end, None);
        assert_eq!(all_ws.trail_start, Some(0));

        // Multispace run detection and cycling.
        assert!(super::is_multispace_at(b"a  b", 1, 1));
        assert!(super::is_multispace_at(b"a  b", 2, 2));
        assert!(!super::is_multispace_at(b"a b", 1, 1));
        let mut pos = 0;
        let pattern = [10u32, 20u32, 30u32];
        assert_eq!(super::cycle_schar_list(&pattern, &mut pos), 10);
        assert_eq!(super::cycle_schar_list(&pattern, &mut pos), 20);
        assert_eq!(super::cycle_schar_list(&pattern, &mut pos), 30);
        assert_eq!(super::cycle_schar_list(&pattern, &mut pos), 10);
    }

    #[test]
    fn format_more_lines_and_truncated_message_slice() {
        let mut buf = [0u8; super::retired::MSG_BUF_LEN];
        let n = super::format_more_lines_message(1, false, &mut buf);
        assert_eq!(&buf[..n], b"1 more line");
        let n = super::format_more_lines_message(5, true, &mut buf);
        assert_eq!(&buf[..n], b"5 more lines (Interrupted)");
        let n = super::format_more_lines_message(-1, false, &mut buf);
        assert_eq!(&buf[..n], b"1 line less");
        let n = super::format_more_lines_message(-4, true, &mut buf);
        assert_eq!(&buf[..n], b"4 fewer lines (Interrupted)");

        assert_eq!(super::truncated_message_slice(b"abc\0def", 16), b"abc");
        assert_eq!(super::truncated_message_slice(b"abcdef", 4), b"abc");
        let stack = super::copy_into_stack_buf::<5>(b"abcdef");
        assert_eq!(&stack, b"abcd\0");

        assert_eq!(super::format_scrollstart(None, 42), b"Unknown\0");
        assert_eq!(
            super::format_scrollstart(Some(b"init.lua"), 17),
            b"init.lua line 17\0"
        );
    }

    #[test]
    fn single_byte_cstrs_progress_status_dialog_and_ext_id_are_safe() {
        for b in 0u8..=255 {
            let entry = super::single_byte_cstr(b);
            assert_eq!(entry[0], b);
            assert_eq!(entry[1], 0);
        }

        assert_eq!(
            super::ProgressStatus::parse(b"success").map(super::ProgressStatus::highlight_group),
            Some(&b"OkMsg"[..])
        );
        assert_eq!(
            super::ProgressStatus::parse(b"failed").map(super::ProgressStatus::highlight_group),
            Some(&b"ErrorMsg"[..])
        );
        assert_eq!(
            super::ProgressStatus::parse(b"running").map(super::ProgressStatus::highlight_group),
            Some(&b"MoreMsg"[..])
        );
        assert_eq!(
            super::ProgressStatus::parse(b"cancel").map(super::ProgressStatus::highlight_group),
            Some(&b"WarningMsg"[..])
        );
        assert_eq!(super::ProgressStatus::parse(b"unknown"), None);

        use super::{DialogResult, YesNoDialog};
        assert_eq!(YesNoDialog::Binary.labels(), c"&Yes\n&No");
        assert_eq!(YesNoDialog::WithCancel.labels(), c"&Yes\n&No\n&Cancel");
        assert_eq!(
            YesNoDialog::WithAllCancel.labels(),
            c"&Yes\n&No\nSave &All\n&Discard All\n&Cancel"
        );
        assert_eq!(YesNoDialog::Binary.map_selection(1), DialogResult::Yes);
        assert_eq!(YesNoDialog::Binary.map_selection(2), DialogResult::No);
        assert_eq!(YesNoDialog::Binary.map_selection(0), DialogResult::No);
        assert_eq!(
            YesNoDialog::WithCancel.map_selection(0),
            DialogResult::Cancel
        );
        assert_eq!(
            YesNoDialog::WithAllCancel.map_selection(3),
            DialogResult::All
        );
        assert_eq!(
            YesNoDialog::WithAllCancel.map_selection(4),
            DialogResult::DiscardAll
        );
        assert_eq!(
            YesNoDialog::WithAllCancel.map_selection(99),
            DialogResult::Cancel
        );

        let (next, obj) = super::next_ext_message_id(super::integer(7), 7);
        assert_eq!(next, 8);
        assert_eq!(super::api_object_integer(obj), Some(8));
        let (same_next, same_obj) = super::next_ext_message_id(super::integer(3), 7);
        assert_eq!(same_next, 7);
        assert_eq!(super::api_object_integer(same_obj), Some(7));
        let (nil_next, _) = super::next_ext_message_id(super::nil_object(), 7);
        assert_eq!(nil_next, 7);

        let saved = super::host::get_message_id();
        super::host::set_message_id(super::integer(42));
        assert_eq!(
            super::api_object_integer(super::host::get_message_id()),
            Some(42)
        );
        super::host::set_message_id(saved);

        let empty_arr = crate::script::api_object::ApiArray {
            size: 0,
            capacity: 0,
            items: core::ptr::null_mut(),
        };
        let (pairs, size, source) = super::build_progress_pairs(super::integer(5), empty_arr, None);
        assert_eq!(size, 2);
        assert_eq!(pairs[0].key.size, 2);
        assert_eq!(pairs[1].key.size, 4);
        assert!(!source.is_null());
    }

    #[test]
    fn safe_special_text_slice_invreg_and_source_location_work() {
        let ascii_print = |c: i32| (32..=126).contains(&c);
        let write_ctrl = |c: i32, dst: &mut [u8]| {
            if (0..32).contains(&c) && dst.len() >= 2 {
                dst[0] = b'^';
                dst[1] = (c as u8) ^ 0x40;
                2
            } else {
                0
            }
        };

        // Plain ASCII byte
        let (consumed, part) =
            super::special_text_slice_with(b"abc", false, false, ascii_print, write_ctrl);
        assert_eq!(consumed, 1);
        assert_eq!(part.as_bytes(), b"a");

        // Space and `<` only become special key names when flags are set.
        let (c_space, p_space) =
            super::special_text_slice_with(b" ", true, false, ascii_print, write_ctrl);
        assert_eq!(c_space, 1);
        assert_eq!(p_space.as_bytes(), b"<Space>");

        let (c_lt, p_lt) =
            super::special_text_slice_with(b"<", false, true, ascii_print, write_ctrl);
        assert_eq!(c_lt, 1);
        assert_eq!(p_lt.as_bytes(), b"<lt>");

        // Multibyte UTF-8 unescape path
        let (c_utf8, p_utf8) =
            super::special_text_slice_with("한a".as_bytes(), false, false, ascii_print, write_ctrl);
        assert_eq!(c_utf8, "한".len());
        assert_eq!(p_utf8.as_bytes(), "한".as_bytes());

        // format_invreg_error formats cleanly and truncates safely on small buffers
        let mut buf = [0xffu8; 64];
        let n = super::format_invreg_error(b"?", &mut buf);
        assert_eq!(&buf[..=n], b"E354: Invalid register name: '?'\0");

        let mut tiny = [0xffu8; 8];
        let n_tiny = super::format_invreg_error(b"xyz", &mut tiny);
        assert_eq!(n_tiny, 7);
        assert_eq!(&tiny, b"E354: I\0");

        // SourceLocation strips trailing NUL in name_bytes while keeping NUL-terminated name_ptr
        let loc = super::SourceLocation {
            name: Some(b"init.lua\0".to_vec()),
            line: 12,
        };
        assert_eq!(loc.name_bytes(), Some(b"init.lua".as_slice()));
        assert!(!loc.name_ptr().is_null());
        let anon = super::SourceLocation {
            name: None,
            line: 0,
        };
        assert_eq!(anon.name_bytes(), None);
        assert!(anon.name_ptr().is_null());
    }

    #[test]
    fn stage3_safe_cluster_progress_and_pager_helpers_work() {
        // Pure Safe Rust cluster_slice handles ASCII, UTF-8, and combining marks.
        assert_eq!(super::cluster_slice(b"abc", true), 1);
        assert_eq!(super::cluster_slice("한a".as_bytes(), false), 3);
        assert_eq!(super::cluster_slice("e\u{0301}x".as_bytes(), false), 3);

        // Progress prefix formatting emits typed highlight groups and NUL-terminated chunks.
        let resolve = |g: &[u8]| match g {
            b"OkMsg" => 11,
            b"ErrorMsg" => 12,
            b"MoreMsg" => 13,
            b"WarningMsg" => 14,
            _ => 0,
        };
        assert!(super::format_progress_prefix_chunks(None, b"", 0, resolve).is_empty());
        assert!(
            super::format_progress_prefix_chunks(Some(b""), b"success", -1, resolve).is_empty()
        );

        let title_only = super::format_progress_prefix_chunks(Some(b"LSP"), b"running", 0, resolve);
        assert_eq!(title_only.len(), 2);
        assert_eq!(title_only[0].bytes(), b"LSP");
        assert_eq!(title_only[0].highlight, 13);
        assert_eq!(title_only[1].bytes(), b": ");
        assert_eq!(title_only[1].highlight, 0);

        let full = super::format_progress_prefix_chunks(Some(b"Build"), b"success", 42, resolve);
        assert_eq!(full.len(), 3);
        assert_eq!(full[0].bytes(), b"Build");
        assert_eq!(full[0].highlight, 11);
        assert_eq!(full[1].bytes(), b": ");
        assert_eq!(full[2].bytes(), b" 42% ");
        assert_eq!(full[2].highlight, 14);

        // Pager and wait-return key classification.
        use super::PagerAction;
        assert_eq!(
            super::classify_pager_key(i32::from(b'k'), 24),
            PagerAction::Scroll(-1)
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b'j'), 24),
            PagerAction::Scroll(1)
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b'u'), 24),
            PagerAction::Scroll(-12)
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b'd'), 24),
            PagerAction::Scroll(12)
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b'b'), 24),
            PagerAction::Scroll(-23)
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b' '), 24),
            PagerAction::Scroll(23)
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b'g'), 24),
            PagerAction::Scroll(-999999)
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b'G'), 24),
            PagerAction::ScrollToEnd
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b':'), 24),
            PagerAction::Exit {
                enter_cmdline: true
            }
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b'q'), 24),
            PagerAction::Exit {
                enter_cmdline: false
            }
        );
        assert_eq!(
            super::classify_pager_key(i32::from(b'?'), 24),
            PagerAction::ShowHelp
        );

        assert!(super::is_wait_return_back_key(i32::from(b'b')));
        assert!(!super::is_wait_return_back_key(i32::from(b'j')));
        assert!(super::is_wait_return_forward_key(i32::from(b'j')));
        assert!(super::is_wait_return_dismiss_key(13));
        assert!(super::is_wait_return_cmdline_key(i32::from(b':')));
        assert!(!super::is_wait_return_cmdline_key(i32::from(b'q')));

        // Redirection column advancement handles printable bytes, tabs, and newlines.
        let prev_col =
            super::host::redirection_column().swap(0, core::sync::atomic::Ordering::Relaxed);
        super::advance_redirection_column(b'a');
        assert_eq!(
            super::host::redirection_column().load(core::sync::atomic::Ordering::Relaxed),
            1
        );
        super::advance_redirection_column(b'\t');
        assert_eq!(
            super::host::redirection_column().load(core::sync::atomic::Ordering::Relaxed),
            8
        );
        super::advance_redirection_column(b'\n');
        assert_eq!(
            super::host::redirection_column().load(core::sync::atomic::Ordering::Relaxed),
            0
        );
        super::host::redirection_column().store(prev_col, core::sync::atomic::Ordering::Relaxed);

        let none_api = super::api_string_opt_cstr(None);
        assert!(none_api.data.is_null());
        assert_eq!(none_api.size, 0);
        let some_api = super::api_string_opt_cstr(Some(c"echomsg"));
        assert!(!some_api.data.is_null());
        assert_eq!(some_api.size, 7);

        let (empty_ptr, empty_len, empty_cap) = super::alloc_c_slice::<i32>(&[]);
        assert!(empty_ptr.is_null());
        assert_eq!(empty_len, 0);
        assert_eq!(empty_cap, 0);
    }
}
