//! A fake editor for driving the client in `cargo test`.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;

use super::{Bufnr, Choose, EditorPort, FormatChoice, LogLevel};
use crate::runtime_rs::lsp::json::Json;
use crate::script::Object;

thread_local! {
    static QUEUE: RefCell<Vec<Box<dyn FnOnce()>>> = const { RefCell::new(Vec::new()) };
}

/// Runs `vim.schedule`d callbacks until the queue is empty.
pub(crate) fn run_scheduled() {
    loop {
        let batch = QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()));
        if batch.is_empty() {
            return;
        }
        for f in batch {
            f();
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct FakeBuf {
    pub(crate) name: String,
    pub(crate) lines: Vec<String>,
    pub(crate) filetype: String,
}

type Deferred = Vec<(u64, Box<dyn FnOnce()>)>;

#[derive(Default)]
pub(crate) struct FakeEditor {
    pub(crate) bufs: RefCell<HashMap<i32, FakeBuf>>,
    pub(crate) current: RefCell<i32>,
    pub(crate) cwd: PathBuf,
    pub(crate) autocmds: RefCell<Vec<(String, Option<Bufnr>, Json)>>,
    pub(crate) messages: RefCell<Vec<String>>,
    pub(crate) deferred: RefCell<Deferred>,
    pub(crate) enable_autocmd: RefCell<bool>,
    pub(crate) choices: RefCell<Vec<Choose>>,
    pub(crate) lines_fetched: Cell<usize>,
}

impl FakeEditor {
    pub(crate) fn add_buf(&self, nr: i32, buf: FakeBuf) {
        self.bufs.borrow_mut().insert(nr, buf);
        *self.current.borrow_mut() = nr;
    }

    pub(crate) fn events(&self, event: &str) -> Vec<Json> {
        self.autocmds
            .borrow()
            .iter()
            .filter(|(e, _, _)| e == event)
            .map(|(_, _, d)| d.clone())
            .collect()
    }

    fn buf(&self, buf: Bufnr) -> Option<FakeBuf> {
        self.bufs.borrow().get(&buf.0).cloned()
    }
}

impl EditorPort for FakeEditor {
    fn current_buf(&self) -> Bufnr {
        Bufnr(*self.current.borrow())
    }
    fn buf_is_valid(&self, buf: Bufnr) -> bool {
        self.buf(buf).is_some()
    }
    fn buf_is_loaded(&self, buf: Bufnr) -> bool {
        self.buf(buf).is_some()
    }
    fn buf_name(&self, buf: Bufnr) -> String {
        self.buf(buf).map(|b| b.name).unwrap_or_default()
    }
    fn buf_lines(&self, buf: Bufnr) -> Vec<String> {
        let lines = self.buf(buf).map(|b| b.lines).unwrap_or_default();
        self.lines_fetched
            .set(self.lines_fetched.get() + lines.len());
        lines
    }
    fn buf_lines_range(&self, buf: Bufnr, start: usize, end: usize) -> Vec<String> {
        let out = self
            .buf(buf)
            .map(|b| {
                let lo = start.min(b.lines.len());
                let hi = end.min(b.lines.len());
                if lo >= hi {
                    Vec::new()
                } else {
                    b.lines[lo..hi].to_vec()
                }
            })
            .unwrap_or_default();
        self.lines_fetched.set(self.lines_fetched.get() + out.len());
        out
    }
    fn buf_line(&self, buf: Bufnr, line_0based: usize) -> Option<String> {
        let line = self
            .buf(buf)
            .and_then(|b| b.lines.get(line_0based).cloned());
        if line.is_some() {
            self.lines_fetched.set(self.lines_fetched.get() + 1);
        }
        line
    }
    fn filetype(&self, buf: Bufnr) -> String {
        self.buf(buf).map(|b| b.filetype).unwrap_or_default()
    }
    fn buftype(&self, _buf: Bufnr) -> String {
        String::new()
    }
    fn fileformat(&self, _buf: Bufnr) -> String {
        "unix".into()
    }
    fn eol(&self, _buf: Bufnr) -> bool {
        true
    }
    fn cwd(&self) -> PathBuf {
        self.cwd.clone()
    }
    fn executable(&self, _command: &str) -> bool {
        true
    }

    fn stdpath_log(&self) -> String {
        std::env::temp_dir()
            .join("rvi-lsp-test-log")
            .display()
            .to_string()
    }
    fn exec_autocmds(&self, event: &str, buf: Option<Bufnr>, data: Json) {
        self.autocmds
            .borrow_mut()
            .push((event.to_string(), buf, data));
    }
    fn in_fast_event(&self) -> bool {
        false
    }
    fn notify(&self, msg: &str, _level: Option<LogLevel>) {
        self.messages.borrow_mut().push(msg.to_string());
    }
    fn echo_err(&self, msg: &str) {
        self.messages.borrow_mut().push(msg.to_string());
    }
    fn schedule(&self, f: Box<dyn FnOnce()>) {
        QUEUE.with(|q| q.borrow_mut().push(f));
    }
    fn defer(&self, ms: u64, f: Box<dyn FnOnce()>) {
        self.deferred.borrow_mut().push((ms, f));
    }
    fn set_enable_autocmd(&self, on: bool) {
        *self.enable_autocmd.borrow_mut() = on;
    }
    fn redo_filetype_autocmds(&self) {}
    fn attach_buffer(&self, _buf: Bufnr) {}
    fn exec_autocmds_pattern(&self, event: &str, _pattern: Option<&str>, data: Json) {
        self.exec_autocmds(event, None, data);
    }
    fn create_namespace(&self, _name: &str) -> u32 {
        1
    }
    fn select(
        &self,
        _items: Vec<Object>,
        _prompt: &str,
        _kind: &str,
        _format: FormatChoice,
        on_choice: Choose,
    ) -> Result<(), String> {
        self.choices.borrow_mut().push(on_choice);
        Ok(())
    }
    fn open_external(&self, _uri: &str) -> Result<(), Option<String>> {
        Err(None)
    }
    fn redraw(&self) {}
    fn attach_pull_diagnostics(&self, _buf: Bufnr) -> Result<(), String> {
        Ok(())
    }
    fn start_timer(&self, ms: u64, f: Box<dyn FnOnce()>) -> super::CancelTimer {
        let pending = std::rc::Rc::new(RefCell::new(Some(f)));
        let callback = pending.clone();
        self.defer(
            ms,
            Box::new(move || {
                let f = callback.borrow_mut().take();
                if let Some(f) = f {
                    f();
                }
            }),
        );
        Box::new(move || drop(pending.borrow_mut().take()))
    }
    fn wait(&self, _ms: u64, _interval: u64, cond: &mut dyn FnMut() -> bool) -> Result<bool, i32> {
        run_scheduled();
        if cond() { Ok(true) } else { Err(-1) }
    }
}
