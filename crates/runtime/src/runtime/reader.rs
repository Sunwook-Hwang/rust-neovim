//! Physical and continued Vimscript lines from a file, a string or the lines of a buffer.
use super::{
    lines::{LineContinuation, classify_continued_line},
    script_bytes::{ScriptReader, script_read_line},
};
use crate::value::{
    execution_stack,
    mbyte::{TextConversion, replacing_conversion},
};
use core::{
    cell::{Cell, RefCell},
    ffi::CStr,
};
use reovim_base::line_source::{
    BodyKind, BodyState, LineSource, RunningBody, SourceKind, SourceLine,
};
use reovim_expr::value::expression::evaluator::debugger::retired::{
    dbg_find_breakpoint, entry_dbg_breakpoint as dbg_breakpoint,
};
use std::ffi::CString;

/// Where the lines of a script are.
pub(super) enum Input {
    File(ScriptReader),
    /// The lines that are still to be read, from a string or a buffer.
    Lines(std::vec::IntoIter<CString>),
}

/// The text that is read for one line, in the steps that C reads it in: what comes after a NUL, or
/// after the end of a step, depends on them.
#[derive(Default)]
struct LineBuffer {
    bytes: Vec<u8>,
    len: usize,
    /// The size that C has allocated by now, `ga_maxlen`.
    room: usize,
}

impl LineBuffer {
    fn start(&mut self) {
        self.len = 0;
        self.room = 0;
    }

    /// `ga_grow()` of an array that grows by 250.
    fn grow(&mut self, count: usize) {
        if self.room - self.len < count {
            self.room = self.len + count.max(250).max(self.len / 2);
        }
        if self.bytes.len() < self.room {
            self.bytes.resize(self.room, 0);
        }
    }

    fn append(&mut self, text: &[u8]) {
        self.grow(text.len());
        self.bytes[self.len..self.len + text.len()].copy_from_slice(text);
        self.len += text.len();
    }

    /// Whether the last step filled all the room and has not seen the end of the line.
    fn is_cut(&self) -> bool {
        self.room - self.len == 1 && !self.text().ends_with(b"\n")
    }

    fn text(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

struct Reading {
    input: Input,
    buffer: LineBuffer,
    #[cfg(windows)]
    fileformat: i32,
}

impl Reading {
    /// Reads one line and the ones that a CTRL-V joins to it. The second value is their number.
    fn read(&mut self) -> Option<(SourceLine, i32)> {
        if matches!(&self.input, Input::Lines(lines) if lines.len() == 0) {
            return None;
        }
        let line = &mut self.buffer;
        line.start();
        let mut have_read = false;
        let mut joined = 0;
        loop {
            line.grow(120);
            match &mut self.input {
                Input::Lines(lines) => {
                    let Some(text) = lines.next() else {
                        break;
                    };
                    line.append(text.to_bytes());
                    line.append(b"\0");
                }
                Input::File(file) => {
                    let Some(n) = script_read_line(file, &mut line.bytes[line.len..line.room])
                    else {
                        break;
                    };
                    line.len += n;
                }
            }
            #[cfg(windows)]
            if self.fileformat == 1 && (line.text() == [26] || line.text().ends_with(b"\n\x1a")) {
                line.len -= 1;
                break;
            }
            have_read = true;
            if line.is_cut() {
                continue;
            }
            if line.text().ends_with(b"\n") {
                #[cfg(windows)]
                {
                    let dos = line.text().ends_with(b"\r\n");
                    if self.fileformat == -1 {
                        self.fileformat = i32::from(dos);
                    }
                    if self.fileformat == 1 {
                        if dos {
                            line.len -= 1;
                            line.bytes[line.len - 1] = b'\n';
                        } else {
                            self.fileformat = 0;
                        }
                    }
                }
                let before_newline = &line.text()[..line.len - 1];
                let controls = before_newline.iter().rev().take_while(|&&c| c == 22);
                if controls.count() % 2 == 1 {
                    joined += 1;
                    continue;
                }
                line.len -= 1;
            }
            break;
        }
        have_read.then(|| {
            let text = line.text();
            let end = memchr::memchr(0, text).unwrap_or(text.len());
            (SourceLine::copy_of(&text[..end]), 1 + joined)
        })
    }
}

fn source_line(set: Option<i32>) -> i32 {
    if let Some(line) = set {
        execution_stack::set_line(line);
    }
    execution_stack::line()
}

/// A script that runs. The commands that run between its lines reach it too, so all of it is in
/// cells, and none of them is borrowed while a command runs.
pub(super) struct RunningScript {
    reading: RefCell<Reading>,
    is_file: bool,
    /// The line after the last one that was handed over, when it was looked at.
    next: Cell<Option<SourceLine>>,
    name: CString,
    state: BodyState,
    conversion: RefCell<Option<TextConversion>>,
}

impl RunningScript {
    /// `first` is the line of the buffer that a range starts at, else 1.
    pub(super) fn new(input: Input, name: &CStr, first: i32) -> Self {
        let state = BodyState::start(dbg_find_breakpoint(true, name, 0));
        state.line.set(first - 1);
        Self {
            is_file: matches!(input, Input::File(_)),
            reading: RefCell::new(Reading {
                input,
                buffer: LineBuffer::default(),
                #[cfg(windows)]
                fileformat: if super::retired::ffs_is_empty() {
                    1
                } else {
                    -1
                },
            }),
            next: Cell::new(None),
            name: name.to_owned(),
            state,
            conversion: RefCell::new(None),
        }
    }

    pub(super) fn converts_from(&self, encoding: &CStr) {
        let to = reovim_base::option_values::ENCODING.read();
        *self.conversion.borrow_mut() = replacing_conversion(encoding, &to);
    }

    pub(super) fn converted(&self, line: SourceLine) -> SourceLine {
        let text = match &*self.conversion.borrow() {
            Some(convert) => convert(line.to_bytes()),
            None => None,
        };
        text.map_or(line, |text| SourceLine::copy_of(&text))
    }

    fn read_line(&self) -> Option<SourceLine> {
        let read = self.reading.borrow_mut().read();
        // The number goes up at the end too.
        let count = read.as_ref().map_or(1, |(_, count)| *count);
        self.state.line.update(|line| line + count);
        let (line, _) = read?;
        crate::upcalls_l5_input::reovim_upcall_l5i_os_line_breakcheck();
        Some(line)
    }

    /// `line` with the lines after it that continue it.
    fn joined(&self, line: SourceLine) -> SourceLine {
        self.state.line.update(|line| line - 1);
        let mut next = self.read_line();
        let mut text = Vec::new();
        while let Some(raw) = &next {
            let rest = match classify_continued_line(raw.to_bytes()) {
                LineContinuation::NotContinued => break,
                LineContinuation::Comment => &[][..],
                LineContinuation::Continued(rest) => rest,
            };
            if text.is_empty() {
                text.extend_from_slice(line.to_bytes());
            }
            text.extend_from_slice(rest);
            next = self.read_line();
        }
        self.next.set(next);
        if text.is_empty() {
            line
        } else {
            SourceLine::copy_of(&text)
        }
    }
}

impl LineSource for RunningScript {
    fn next_line(&self, _: i32, _: i32, join: bool) -> Option<SourceLine> {
        if self.is_file && self.state.is_outdated() {
            let breakpoint = dbg_find_breakpoint(true, &self.name, source_line(None));
            self.state.set_breakpoint(breakpoint);
        }
        if reovim_base::editor_globals::do_profiling() == 1 {
            crate::upcalls_features::reovim_upcall_feat_prof_script_line_end();
        }
        source_line(Some(self.state.line.get() + 1));
        let mut line = if self.state.finished.get() {
            None
        } else if let Some(next) = self.next.take() {
            self.state.line.update(|line| line + 1);
            Some(next)
        } else {
            self.read_line()
        };
        if line.is_some() && reovim_base::editor_globals::do_profiling() == 1 {
            crate::upcalls_features::reovim_upcall_feat_prof_script_line_start();
        }
        if join && !super::retired::cpo_has_c() {
            line = line.map(|line| self.joined(line));
        }
        line = line.map(|line| self.converted(line));
        if self.is_file && self.state.stops_at(|| source_line(None)) {
            let lnum = source_line(None);
            dbg_breakpoint(&self.name, lnum);
            self.state
                .set_breakpoint(dbg_find_breakpoint(true, &self.name, lnum));
        }
        line
    }
    fn kind(&self) -> SourceKind {
        SourceKind::Script
    }
    fn body(&self) -> Option<RunningBody<'_>> {
        Some(RunningBody {
            kind: BodyKind::Script,
            state: &self.state,
        })
    }
    fn line_number(&self) -> Option<i32> {
        Some(self.state.line.get())
    }
    fn set_script_encoding(&self, name: &CStr) -> bool {
        self.converts_from(name);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{Input, LineBuffer, Reading};

    fn lines(texts: &[&str]) -> Vec<(Vec<u8>, i32)> {
        let texts: Vec<_> = texts
            .iter()
            .map(|text| std::ffi::CString::new(*text).unwrap())
            .collect();
        let mut reading = Reading {
            input: Input::Lines(texts.into_iter()),
            buffer: LineBuffer::default(),
            #[cfg(windows)]
            fileformat: -1,
        };
        core::iter::from_fn(|| reading.read())
            .map(|(line, count)| (line.to_bytes().to_vec(), count))
            .collect()
    }

    #[test]
    fn a_string_is_read_line_by_line() {
        let read = lines(&["echo 1", "", "echo 2"]);
        assert_eq!(
            read,
            [
                (b"echo 1".to_vec(), 1),
                (Vec::new(), 1),
                (b"echo 2".to_vec(), 1)
            ]
        );
        assert!(lines(&[]).is_empty());
    }

    /// In nvim too: with its NUL such a line leaves one byte, as a line does that goes on.
    #[test]
    fn a_line_of_248_bytes_in_a_string_hides_the_next_one() {
        let long = "x".repeat(248);
        assert_eq!(lines(&[&long, "echo 1", "echo 2"]).len(), 2);
        for len in [247, 249] {
            assert_eq!(lines(&["x".repeat(len).as_str(), "echo 1"]).len(), 2);
        }
    }
}
