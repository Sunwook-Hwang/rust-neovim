//! Order-preserving background JSON parser for LSP `textDocument/publishDiagnostics`.
//!
//! Runs on a single FIFO worker thread so per-client message ordering is preserved
//! while keeping large diagnostic JSON decoding off the main editor loop.
//! Any malformed JSON, unexpected field, or non-standard diagnostic falls back cleanly
//! to the standard Lua `vim.json.decode` path.

use super::diagnostic_store::{
    DiagCode, StrSpan, TAG_DEPRECATED, TAG_UNNECESSARY, arena_push, arena_push_dedup,
};
use crate::ffi::libuv;
use core::ffi::c_void;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread;

pub(super) struct ParsedLspItem {
    pub(super) lnum: i32,
    pub(super) start_char: i32,
    pub(super) end_lnum: i32,
    pub(super) end_char: i32,
    pub(super) severity: i32,
    pub(super) has_severity: bool,
    pub(super) message: StrSpan,
    pub(super) source: StrSpan,
    pub(super) code: DiagCode,
    pub(super) tags: u8,
    pub(super) has_tags: bool,
    pub(super) raw_tags: Option<Box<[i32]>>,
}

pub(super) struct ParsedPublishDiag {
    pub(super) uri: String,
    pub(super) items: Vec<ParsedLspItem>,
    pub(super) arena: Vec<u8>,
}

pub(super) enum ParsedJsonVal {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(StrSpan),
    Array(Vec<ParsedJsonVal>),
    Object(Vec<(StrSpan, ParsedJsonVal)>),
}

pub(super) struct ParsedJsonDoc {
    pub(super) root: ParsedJsonVal,
    pub(super) arena: Vec<u8>,
}

pub(super) struct CompletedJob {
    pub(super) job_id: u64,
    pub(super) parsed: Option<ParsedPublishDiag>,
}

pub(super) struct CompletedJsonJob {
    pub(super) job_id: u64,
    pub(super) parsed: Option<ParsedJsonDoc>,
}

enum ParseJobKind {
    PublishDiag,
    GenericJson,
}

struct ParseJob {
    job_id: u64,
    kind: ParseJobKind,
    body: Vec<u8>,
    async_raw: usize,
}

static NEXT_JOB_ID: AtomicU64 = AtomicU64::new(1);
static COMPLETED: OnceLock<Mutex<VecDeque<CompletedJob>>> = OnceLock::new();
static COMPLETED_JSON: OnceLock<Mutex<VecDeque<CompletedJsonJob>>> = OnceLock::new();
static WORKER_TX: OnceLock<mpsc::Sender<ParseJob>> = OnceLock::new();

fn completed_queue() -> &'static Mutex<VecDeque<CompletedJob>> {
    COMPLETED.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn completed_json_queue() -> &'static Mutex<VecDeque<CompletedJsonJob>> {
    COMPLETED_JSON.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn worker_tx() -> &'static mpsc::Sender<ParseJob> {
    WORKER_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<ParseJob>();
        let _ = thread::Builder::new()
            .name("rvim-lsp-json".to_owned())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    match job.kind {
                        ParseJobKind::PublishDiag => {
                            let parsed = parse_publish_diagnostics(&job.body).ok();
                            if let Ok(mut q) = completed_queue().lock() {
                                q.push_back(CompletedJob {
                                    job_id: job.job_id,
                                    parsed,
                                });
                            }
                        }
                        ParseJobKind::GenericJson => {
                            let parsed = parse_generic_json(&job.body).ok();
                            if let Ok(mut q) = completed_json_queue().lock() {
                                q.push_back(CompletedJsonJob {
                                    job_id: job.job_id,
                                    parsed,
                                });
                            }
                        }
                    }
                    if job.async_raw != 0 {
                        // SAFETY: `async_raw` is a module-level `uv_async_t` kept alive
                        // for the lifetime of the Lua state; `uv_async_send` is thread-safe.
                        unsafe {
                            let _ = libuv::uv_async_send(job.async_raw as *mut c_void);
                        }
                    }
                }
            });
        tx
    })
}

pub(super) fn submit_parse_job(body: Vec<u8>, async_raw: *mut c_void) -> u64 {
    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let _ = worker_tx().send(ParseJob {
        job_id,
        kind: ParseJobKind::PublishDiag,
        body,
        async_raw: async_raw as usize,
    });
    job_id
}

pub(super) fn submit_json_parse_job(body: Vec<u8>, async_raw: *mut c_void) -> u64 {
    let job_id = NEXT_JOB_ID.fetch_add(1, Ordering::Relaxed);
    let _ = worker_tx().send(ParseJob {
        job_id,
        kind: ParseJobKind::GenericJson,
        body,
        async_raw: async_raw as usize,
    });
    job_id
}

pub(super) fn poll_completed_job() -> Option<CompletedJob> {
    completed_queue().lock().ok()?.pop_front()
}

pub(super) fn poll_completed_json_job() -> Option<CompletedJsonJob> {
    completed_json_queue().lock().ok()?.pop_front()
}

struct JsonScanner<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonScanner<'a> {
    #[inline]
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    #[inline]
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    #[inline]
    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    #[inline]
    fn expect_byte(&mut self, expected: u8) -> Result<(), ()> {
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(())
        }
    }

    fn parse_i64(&mut self) -> Result<i64, ()> {
        self.skip_ws();
        let start = self.pos;
        if self.bytes.get(self.pos) == Some(&b'-') {
            self.pos += 1;
        }
        let digit_start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == digit_start {
            return Err(());
        }
        // Reject floats/exponents so non-integer JSON numbers fall back cleanly.
        if matches!(self.bytes.get(self.pos), Some(b'.' | b'e' | b'E')) {
            return Err(());
        }
        let s = core::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| ())?;
        s.parse::<i64>().map_err(|_| ())
    }

    fn parse_i32(&mut self) -> Result<i32, ()> {
        let v = self.parse_i64()?;
        i32::try_from(v).map_err(|_| ())
    }

    fn parse_hex4(&mut self) -> Result<u16, ()> {
        if self.pos + 4 > self.bytes.len() {
            return Err(());
        }
        let mut val = 0u16;
        for &b in &self.bytes[self.pos..self.pos + 4] {
            let d = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => return Err(()),
            };
            val = (val << 4) | d;
        }
        self.pos += 4;
        Ok(val)
    }

    fn parse_string_into(&mut self, out: &mut Vec<u8>) -> Result<(), ()> {
        self.expect_byte(b'"')?;
        let mut chunk_start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'"' {
                out.extend_from_slice(&self.bytes[chunk_start..self.pos]);
                self.pos += 1;
                return Ok(());
            }
            if b == b'\\' {
                out.extend_from_slice(&self.bytes[chunk_start..self.pos]);
                self.pos += 1;
                let esc = *self.bytes.get(self.pos).ok_or(())?;
                self.pos += 1;
                match esc {
                    b'"' => out.push(b'"'),
                    b'\\' => out.push(b'\\'),
                    b'/' => out.push(b'/'),
                    b'b' => out.push(0x08),
                    b'f' => out.push(0x0C),
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'u' => {
                        let u1 = self.parse_hex4()?;
                        let ch = if (0xD800..=0xDBFF).contains(&u1) {
                            if self.bytes.get(self.pos) != Some(&b'\\')
                                || self.bytes.get(self.pos + 1) != Some(&b'u')
                            {
                                return Err(());
                            }
                            self.pos += 2;
                            let u2 = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&u2) {
                                return Err(());
                            }
                            let cp =
                                0x10000 + (((u1 as u32 - 0xD800) << 10) | (u2 as u32 - 0xDC00));
                            char::from_u32(cp).ok_or(())?
                        } else {
                            char::from_u32(u1 as u32).ok_or(())?
                        };
                        let mut buf = [0u8; 4];
                        out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                    }
                    _ => return Err(()),
                }
                chunk_start = self.pos;
            } else if b < 0x20 {
                return Err(());
            } else {
                self.pos += 1;
            }
        }
        Err(())
    }

    fn parse_key_into(&mut self, scratch: &mut Vec<u8>) -> Result<(), ()> {
        scratch.clear();
        self.parse_string_into(scratch)
    }

    fn parse_position(&mut self, key_buf: &mut Vec<u8>) -> Result<(i32, i32), ()> {
        self.expect_byte(b'{')?;
        let mut line = None;
        let mut character = None;
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Err(());
        }
        loop {
            self.parse_key_into(key_buf)?;
            self.expect_byte(b':')?;
            match key_buf.as_slice() {
                b"line" => line = Some(self.parse_i32()?),
                b"character" => character = Some(self.parse_i32()?),
                _ => return Err(()),
            }
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(()),
            }
        }
        Ok((line.ok_or(())?, character.ok_or(())?))
    }

    fn parse_range(&mut self, key_buf: &mut Vec<u8>) -> Result<(i32, i32, i32, i32), ()> {
        self.expect_byte(b'{')?;
        let mut start = None;
        let mut end = None;
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Err(());
        }
        loop {
            self.parse_key_into(key_buf)?;
            self.expect_byte(b':')?;
            match key_buf.as_slice() {
                b"start" => start = Some(self.parse_position(key_buf)?),
                b"end" => end = Some(self.parse_position(key_buf)?),
                _ => return Err(()),
            }
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(()),
            }
        }
        let (sl, sc) = start.ok_or(())?;
        let (el, ec) = end.ok_or(())?;
        Ok((sl, sc, el, ec))
    }

    fn parse_diagnostic(
        &mut self,
        arena: &mut Vec<u8>,
        last_src: &mut StrSpan,
        key_buf: &mut Vec<u8>,
        val_buf: &mut Vec<u8>,
    ) -> Result<ParsedLspItem, ()> {
        self.expect_byte(b'{')?;
        let mut range = None;
        let mut severity = 1i32;
        let mut has_severity = false;
        let mut message = StrSpan::NONE;
        let mut source = StrSpan::NONE;
        let mut code = DiagCode::None;
        let mut tags = 0u8;
        let mut has_tags = false;
        let mut raw_tags: Option<Box<[i32]>> = None;

        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Err(());
        }
        loop {
            self.parse_key_into(key_buf)?;
            self.expect_byte(b':')?;
            match key_buf.as_slice() {
                b"range" => range = Some(self.parse_range(key_buf)?),
                b"severity" => {
                    let sev = self.parse_i32()?;
                    if !(1..=4).contains(&sev) {
                        return Err(());
                    }
                    severity = sev;
                    has_severity = true;
                }
                b"message" => {
                    val_buf.clear();
                    self.parse_string_into(val_buf)?;
                    message = arena_push(arena, val_buf);
                }
                b"source" => {
                    val_buf.clear();
                    self.parse_string_into(val_buf)?;
                    source = arena_push_dedup(arena, val_buf, last_src);
                }
                b"code" => match self.peek() {
                    Some(b'"') => {
                        val_buf.clear();
                        self.parse_string_into(val_buf)?;
                        code = DiagCode::Span(arena_push(arena, val_buf));
                    }
                    Some(b'-' | b'0'..=b'9') => {
                        code = DiagCode::Int(self.parse_i64()?);
                    }
                    _ => return Err(()),
                },
                b"tags" => {
                    self.expect_byte(b'[')?;
                    has_tags = true;
                    let mut tag_list = Vec::new();
                    if self.peek() != Some(b']') {
                        loop {
                            let tv = self.parse_i32()?;
                            tag_list.push(tv);
                            match tv {
                                1 => tags |= TAG_UNNECESSARY,
                                2 => tags |= TAG_DEPRECATED,
                                _ => {}
                            }
                            match self.peek() {
                                Some(b',') => self.pos += 1,
                                Some(b']') => break,
                                _ => return Err(()),
                            }
                        }
                    }
                    self.expect_byte(b']')?;
                    if !matches!(tag_list.as_slice(), [] | [1] | [2] | [1, 2]) {
                        raw_tags = Some(tag_list.into_boxed_slice());
                    } else {
                        raw_tags = None;
                    }
                }
                // Any non-standard or rich LSP field (`relatedInformation`, `data`,
                // `codeDescription`, etc.) falls back cleanly to standard Lua decoding.
                _ => return Err(()),
            }
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(()),
            }
        }
        let (lnum, start_char, end_lnum, end_char) = range.ok_or(())?;
        if !message.is_some() {
            return Err(());
        }
        Ok(ParsedLspItem {
            lnum,
            start_char,
            end_lnum,
            end_char,
            severity,
            has_severity,
            message,
            source,
            code,
            tags,
            has_tags,
            raw_tags,
        })
    }

    fn expect_null(&mut self) -> Result<(), ()> {
        self.skip_ws();
        if self.bytes.get(self.pos..self.pos + 4) == Some(b"null") {
            self.pos += 4;
            Ok(())
        } else {
            Err(())
        }
    }
}

pub(super) fn parse_publish_diagnostics(body: &[u8]) -> Result<ParsedPublishDiag, ()> {
    let mut sc = JsonScanner::new(body);
    let mut key_buf = Vec::with_capacity(64);
    let mut val_buf = Vec::with_capacity(256);
    let mut arena = Vec::with_capacity(body.len() / 2);
    let mut last_src = StrSpan::NONE;
    let mut items = Vec::new();
    let mut uri: Option<String> = None;
    let mut is_publish = false;
    let mut has_params = false;
    let mut has_diagnostics = false;

    sc.expect_byte(b'{')?;
    if sc.peek() == Some(b'}') {
        return Err(());
    }
    loop {
        sc.parse_key_into(&mut key_buf)?;
        sc.expect_byte(b':')?;
        match key_buf.as_slice() {
            b"jsonrpc" => {
                val_buf.clear();
                sc.parse_string_into(&mut val_buf)?;
                if val_buf.as_slice() != b"2.0" {
                    return Err(());
                }
            }
            b"method" => {
                val_buf.clear();
                sc.parse_string_into(&mut val_buf)?;
                if val_buf.as_slice() != b"textDocument/publishDiagnostics" {
                    return Err(());
                }
                is_publish = true;
            }
            b"params" => {
                has_params = true;
                sc.expect_byte(b'{')?;
                if sc.peek() != Some(b'}') {
                    loop {
                        sc.parse_key_into(&mut key_buf)?;
                        sc.expect_byte(b':')?;
                        match key_buf.as_slice() {
                            b"uri" => {
                                val_buf.clear();
                                sc.parse_string_into(&mut val_buf)?;
                                uri = Some(String::from_utf8(val_buf.clone()).map_err(|_| ())?);
                            }
                            b"version" => {
                                if sc.peek() == Some(b'n') {
                                    sc.expect_null()?;
                                } else {
                                    let _ = sc.parse_i64()?;
                                }
                            }
                            b"diagnostics" => {
                                has_diagnostics = true;
                                sc.expect_byte(b'[')?;
                                if sc.peek() != Some(b']') {
                                    loop {
                                        let item = sc.parse_diagnostic(
                                            &mut arena,
                                            &mut last_src,
                                            &mut key_buf,
                                            &mut val_buf,
                                        )?;
                                        items.push(item);
                                        match sc.peek() {
                                            Some(b',') => sc.pos += 1,
                                            Some(b']') => break,
                                            _ => return Err(()),
                                        }
                                    }
                                }
                                sc.expect_byte(b']')?;
                            }
                            _ => return Err(()),
                        }
                        match sc.peek() {
                            Some(b',') => sc.pos += 1,
                            Some(b'}') => {
                                sc.pos += 1;
                                break;
                            }
                            _ => return Err(()),
                        }
                    }
                } else {
                    sc.pos += 1;
                }
            }
            // Reject `id` or any unknown top-level field.
            _ => return Err(()),
        }
        match sc.peek() {
            Some(b',') => sc.pos += 1,
            Some(b'}') => {
                sc.pos += 1;
                break;
            }
            _ => return Err(()),
        }
    }
    if sc.peek().is_some() || !is_publish || !has_params || !has_diagnostics {
        return Err(());
    }
    let uri = uri.ok_or(())?;
    Ok(ParsedPublishDiag { uri, items, arena })
}

const MAX_JSON_DEPTH: usize = 64;

impl<'a> JsonScanner<'a> {
    fn parse_number_val(&mut self) -> Result<ParsedJsonVal, ()> {
        self.skip_ws();
        let start = self.pos;
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'-' {
            self.pos += 1;
        }
        let digits_start = self.pos;
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'0' {
            self.pos += 1;
        } else {
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
        }
        if self.pos == digits_start {
            return Err(());
        }
        let mut is_float = false;
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            is_float = true;
            self.pos += 1;
            let frac_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == frac_start {
                return Err(());
            }
        }
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'e' | b'E') {
            is_float = true;
            self.pos += 1;
            if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            let exp_start = self.pos;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            if self.pos == exp_start {
                return Err(());
            }
        }
        let slice = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| ())?;
        if !is_float {
            // vim.json.decode() decides what an integer beyond int64 is.
            return slice.parse().map(ParsedJsonVal::Int).map_err(|_| ());
        }
        let fv = slice.parse::<f64>().map_err(|_| ())?;
        if !fv.is_finite() {
            return Err(());
        }
        Ok(ParsedJsonVal::Float(fv))
    }

    fn parse_any_val(
        &mut self,
        arena: &mut Vec<u8>,
        scratch: &mut Vec<u8>,
        depth: usize,
    ) -> Result<ParsedJsonVal, ()> {
        if depth > MAX_JSON_DEPTH {
            return Err(());
        }
        match self.peek().ok_or(())? {
            b'"' => {
                scratch.clear();
                self.parse_string_into(scratch)?;
                Ok(ParsedJsonVal::Str(arena_push(arena, scratch)))
            }
            b'{' => {
                self.pos += 1;
                let mut pairs = Vec::new();
                if self.peek() == Some(b'}') {
                    self.pos += 1;
                    return Ok(ParsedJsonVal::Object(pairs));
                }
                loop {
                    scratch.clear();
                    self.parse_string_into(scratch)?;
                    let key_span = arena_push(arena, scratch);
                    self.expect_byte(b':')?;
                    let val = self.parse_any_val(arena, scratch, depth + 1)?;
                    pairs.push((key_span, val));
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b'}') => {
                            self.pos += 1;
                            break;
                        }
                        _ => return Err(()),
                    }
                }
                Ok(ParsedJsonVal::Object(pairs))
            }
            b'[' => {
                self.pos += 1;
                let mut arr = Vec::new();
                if self.peek() == Some(b']') {
                    self.pos += 1;
                    return Ok(ParsedJsonVal::Array(arr));
                }
                loop {
                    let val = self.parse_any_val(arena, scratch, depth + 1)?;
                    arr.push(val);
                    match self.peek() {
                        Some(b',') => self.pos += 1,
                        Some(b']') => {
                            self.pos += 1;
                            break;
                        }
                        _ => return Err(()),
                    }
                }
                Ok(ParsedJsonVal::Array(arr))
            }
            b't' => {
                if self.bytes.get(self.pos..self.pos + 4) == Some(b"true") {
                    self.pos += 4;
                    Ok(ParsedJsonVal::Bool(true))
                } else {
                    Err(())
                }
            }
            b'f' => {
                if self.bytes.get(self.pos..self.pos + 5) == Some(b"false") {
                    self.pos += 5;
                    Ok(ParsedJsonVal::Bool(false))
                } else {
                    Err(())
                }
            }
            b'n' => {
                if self.bytes.get(self.pos..self.pos + 4) == Some(b"null") {
                    self.pos += 4;
                    Ok(ParsedJsonVal::Null)
                } else {
                    Err(())
                }
            }
            b'-' | b'0'..=b'9' => self.parse_number_val(),
            _ => Err(()),
        }
    }
}

fn parse_generic_json(body: &[u8]) -> Result<ParsedJsonDoc, ()> {
    let mut sc = JsonScanner::new(body);
    let mut arena = Vec::with_capacity(body.len() / 2);
    let mut scratch = Vec::with_capacity(256);
    let root = sc.parse_any_val(&mut arena, &mut scratch, 0)?;
    if sc.peek().is_some() {
        return Err(());
    }
    Ok(ParsedJsonDoc { root, arena })
}
