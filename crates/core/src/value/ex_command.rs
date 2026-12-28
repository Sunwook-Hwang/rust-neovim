//! One Ex command: the record that owns its line, and the borrow of it that a handler runs with.
use super::conditionals::ConditionalStack;
use core::{ffi::CStr, ops::Deref, ops::Range};
use reovim_base::line_source::{LineSource, LineText, SourceKind};
use std::borrow::Cow;

/// Where the words of an argument are in the line of their command; never empty.
struct Words(Vec<Range<usize>>);

/// A part of the line without a NUL, up to the one at `end`.
#[derive(Clone, Copy)]
struct Span {
    from: usize,
    end: usize,
}

impl Span {
    /// No part: it holds no place.
    const NONE: Self = Self {
        from: usize::MAX,
        end: 0,
    };

    #[inline]
    const fn holds(self, at: usize) -> bool {
        self.from <= at && at <= self.end
    }

    const fn is_none(self) -> bool {
        self.from > self.end
    }

    /// The same part after the `cut` bytes at `at` became `put` bytes.
    const fn after_change(self, at: usize, cut: usize, put: usize) -> Self {
        if self.end < at || self.is_none() {
            return self;
        }
        Self {
            from: if self.from > at {
                moved(self.from, cut, put)
            } else {
                self.from
            },
            end: moved(self.end, cut, put),
        }
    }
}

/// The record of one Ex command: its line, where the parts of the command are in it, and what was read
/// from them.
///
/// The line is the record's own text, and a part is an offset in it. So nothing that runs while the
/// command runs, an autocommand or `:normal`, can move or free a part, and a part that moves is a number
/// that changes.
pub struct Exarg {
    /// The line of the command with the NUL that ends it; empty for a command without text. Texts that
    /// stand in for a part of the line are put behind it.
    line: Vec<u8>,
    /// Where the line that is reported in an error starts: a command after a `|` starts a line.
    line_at: usize,
    cmd: Option<usize>,
    arg: Option<usize>,
    next: Option<usize>,
    plus_cmd: Option<PlusCmd>,
    /// Where the text of the command ends, so that no step looks for the NUL in what is behind the
    /// command: a line of many commands would be read again for each of them. Whoever cuts or moves
    /// the text keeps this right.
    text: Span,
    /// The same for the commands behind this one, which its text was cut off from.
    rest: Span,
    /// Where the text starts that [`ExCommand::set_cmd_constant`] put in place of the command.
    stand_in: Option<usize>,
    /// Where the words of the argument are in the line, when the caller gave them one by one and
    /// they are not to be split again.
    words: Option<Box<Words>>,
    error: Option<Cow<'static, CStr>>,
    pub cmdidx: i32,
    pub argt: u32,
    pub skip: i32,
    pub forceit: i32,
    pub addr_count: i32,
    pub line1: i32,
    pub line2: i32,
    pub addr_type: i32,
    pub flags: i32,
    pub do_ecmd_lnum: i32,
    pub append: i32,
    pub usefilter: i32,
    pub amount: i32,
    pub regname: i32,
    pub force_bin: i32,
    pub read_edit: i32,
    pub mkdir_p: i32,
    pub force_ff: i32,
    pub force_enc: i32,
    pub bad_char: i32,
    pub useridx: i32,
}

/// The `+cmd` of a command.
#[derive(Clone, Copy)]
enum PlusCmd {
    InLine(usize),
    Constant(&'static CStr),
}

/// The parts of a command.
#[derive(Clone, Copy)]
enum Text {
    Arg,
    Cmd,
    Next,
    /// The whole line that holds the command.
    Line,
}

/// The place `at` after `cut` bytes before it became `put` bytes.
const fn moved(at: usize, cut: usize, put: usize) -> usize {
    (at + put).saturating_sub(cut)
}

/// The text of `bytes` up to its first NUL.
fn text_with_nul(bytes: &[u8]) -> &CStr {
    CStr::from_bytes_until_nul(bytes).unwrap_or_default()
}

impl Exarg {
    /// A command without text, range or flags.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            line: Vec::new(),
            line_at: 0,
            cmd: None,
            arg: None,
            next: None,
            plus_cmd: None,
            text: Span::NONE,
            rest: Span::NONE,
            stand_in: None,
            words: None,
            error: None,
            cmdidx: 0,
            argt: 0,
            skip: 0,
            forceit: 0,
            addr_count: 0,
            line1: 0,
            line2: 0,
            addr_type: 0,
            flags: 0,
            do_ecmd_lnum: 0,
            append: 0,
            usefilter: 0,
            amount: 0,
            regname: 0,
            force_bin: 0,
            read_edit: 0,
            mkdir_p: 0,
            force_ff: 0,
            force_enc: 0,
            bad_char: 0,
            useridx: 0,
        }
    }

    /// Gives the record the text `line`, whose command starts at byte `cmd` and ends at the NUL `end`
    /// when that is known. A NUL is put behind a line that has none.
    ///
    /// # Panics
    /// When one of the places is not in the line or no NUL is at `end`.
    #[inline]
    pub fn set_line(&mut self, mut line: Vec<u8>, cmd: usize, end: Option<usize>) {
        if line.last() != Some(&0) {
            line.push(0);
        }
        assert!(cmd < line.len() && end.is_none_or(|end| line.get(end) == Some(&0)));
        self.line = line;
        self.line_at = cmd;
        let end = end.unwrap_or_else(|| cmd + text_with_nul(&self.line[cmd..]).count_bytes());
        (self.text, self.rest) = (Span { from: cmd, end }, Span::NONE);
        self.cmd = Some(cmd);
        (self.arg, self.next) = (None, None);
        (self.plus_cmd, self.stand_in, self.words) = (None, None, None);
    }

    /// Gives the record the text `line` with the command name at byte `cmd` and the argument at byte
    /// `arg`, whose words are `words` when they are not to be split again.
    ///
    /// # Panics
    /// When one of the places is not in the line.
    pub fn set_line_of_words(
        &mut self,
        line: Vec<u8>,
        cmd: usize,
        arg: usize,
        words: Option<Vec<Range<usize>>>,
    ) {
        assert!(cmd.max(arg) < line.len());
        self.set_line(line, 0, None);
        (self.cmd, self.arg) = (Some(cmd), Some(arg));
        self.set_words(words);
    }

    /// The text from the address `at` on, up to its NUL; `None` when `at` is not in the line.
    #[must_use]
    pub fn text_at(&self, at: *const u8) -> Option<&CStr> {
        let from = at.addr().checked_sub(self.line.as_ptr().addr())?;
        CStr::from_bytes_until_nul(self.line.get(from..)?).ok()
    }

    /// Takes the line out of the record, where the next command starts in it, and the NUL that ends that
    /// command when it is known.
    #[inline]
    pub fn take_line(&mut self) -> (Vec<u8>, Option<usize>, Option<usize>) {
        let next = self.next.take();
        let end = next.and_then(|next| self.end_of(next));
        (self.text, self.rest) = (Span::NONE, Span::NONE);
        (self.cmd, self.arg, self.plus_cmd, self.words) = (None, None, None, None);
        (core::mem::take(&mut self.line), next, end)
    }

    /// Puts `text` up to its first NUL behind the line and gives its place.
    fn append(&mut self, text: &[u8]) -> usize {
        let at = self.line.len();
        self.line.extend(text.iter().take_while(|&&byte| byte != 0));
        self.line.push(0);
        at
    }

    /// The NUL that ends the text at `start`, when it is known.
    #[inline]
    const fn end_of(&self, start: usize) -> Option<usize> {
        if self.text.holds(start) {
            Some(self.text.end)
        } else if self.rest.holds(start) {
            Some(self.rest.end)
        } else {
            None
        }
    }

    /// The byte at `at` was taken out of its text; what is behind the text did not move.
    const fn shorten_text(&mut self, at: usize) {
        if self.text.holds(at) {
            self.text.end -= 1;
        } else if self.rest.holds(at) {
            self.rest.end -= 1;
        }
    }

    /// There is a NUL at `at` now, which ends the text of the command. Only the text behind the first
    /// place that is cut goes up to the end of the line.
    fn cut(&mut self, at: usize) {
        let cut = if self.text.holds(at) {
            self.text
        } else if self.rest.holds(at) {
            core::mem::replace(&mut self.rest, Span::NONE)
        } else {
            return;
        };
        self.text = Span { end: at, ..cut };
        if self.rest.is_none() && at < cut.end {
            self.rest = Span {
                from: at + 1,
                end: cut.end,
            };
        }
    }

    /// The `cut` bytes at `at` became `put` bytes without a NUL.
    fn change(&mut self, at: usize, cut: usize, put: usize) {
        self.text = self.text.after_change(at, cut, put);
        self.rest = self.rest.after_change(at, cut, put);
    }

    /// The text of the command is the one at `at` now, the last one of the line.
    fn go_to_last(&mut self, at: usize) {
        if self.rest.is_none() {
            self.rest = self.text;
        }
        self.text = Span {
            from: at,
            end: self.line.len() - 1,
        };
    }

    /// The text after the command name; empty when there is none.
    #[inline]
    #[must_use]
    pub fn argument_text(&self) -> LineText<'_> {
        self.line_text(Text::Arg)
    }

    /// The text after the command name, up to its NUL; empty when there is none.
    #[must_use]
    pub fn argument(&self) -> &CStr {
        self.cstr(Text::Arg, 0)
    }

    /// Whether the command has an argument, which can be empty.
    #[must_use]
    pub const fn has_argument(&self) -> bool {
        self.arg.is_some()
    }

    /// Whether a command follows this one.
    #[must_use]
    pub const fn has_next(&self) -> bool {
        self.next.is_some()
    }

    /// Whether the handler left an error.
    #[must_use]
    pub const fn has_error(&self) -> bool {
        self.error.is_some()
    }

    /// The words of the argument when the caller gave them one by one.
    #[must_use]
    pub fn words(&self) -> Option<impl ExactSizeIterator<Item = &[u8]>> {
        let line = self.line.get(self.line_at..).unwrap_or_default();
        self.words
            .as_ref()
            .map(|words| words.0.iter().map(move |word| &line[word.clone()]))
    }

    /// Says where the words of the argument are in the line of the command.
    ///
    /// # Panics
    /// When a word is not in the line.
    fn set_words(&mut self, words: Option<Vec<Range<usize>>>) {
        let line = self.line.get(self.line_at..).unwrap_or_default();
        if let Some(words) = &words {
            assert!(words.iter().all(|word| line.get(word.clone()).is_some()));
        }
        self.words = words.map(|words| Box::new(Words(words)));
    }

    /// The `cut` bytes at `at` of the line became `put` bytes. Like in Neovim a word keeps its length,
    /// also the one that holds the change.
    /// The text that holds the change ends at byte `len` now.
    fn move_words(&mut self, len: usize, at: usize, cut: usize, put: usize) {
        for word in self.words.iter_mut().flat_map(|words| &mut words.0) {
            if word.start > at {
                *word = moved(word.start, cut, put)..moved(word.end, cut, put);
            }
            word.end = word.end.min(len);
            word.start = word.start.min(word.end);
        }
    }

    /// Drops the first word; the argument starts at the next one, or after the last.
    fn drop_first_word(&mut self) {
        if let Some(Words(words)) = self.words.as_deref_mut() {
            let first = words.remove(0);
            self.arg = Some(self.line_at + words.first().map_or(first.end, |next| next.start));
            if words.is_empty() {
                self.words = None;
            }
        }
    }

    /// The argument starts later now: a first word that ended before is dropped, else it loses
    /// what is before the argument.
    fn words_follow_argument(&mut self) {
        let Some(at) = self.arg.map(|arg| arg.saturating_sub(self.line_at)) else {
            return;
        };
        match self.words.as_mut().and_then(|words| words.0.first_mut()) {
            Some(first) if at < first.end => first.start = at,
            Some(_) => self.drop_first_word(),
            None => {}
        }
    }

    /// Whether the caller gave the words of the argument one by one.
    #[must_use]
    pub const fn has_words(&self) -> bool {
        self.words.is_some()
    }

    /// The line from the command name on, up to its NUL; empty when there is none.
    #[must_use]
    pub fn command_text(&self) -> &CStr {
        self.cstr(Text::Cmd, 0)
    }

    /// Where `text` starts in the line; `None` when the command has no such text.
    #[inline]
    const fn place(&self, text: Text) -> Option<usize> {
        match text {
            Text::Arg => self.arg,
            Text::Cmd => self.cmd,
            Text::Next => self.next,
            Text::Line => Some(self.line_at),
        }
    }

    /// `text` from byte `from` on, up to the NUL that comes next.
    #[inline]
    fn bytes(&self, text: Text, from: usize) -> &[u8] {
        let Some(start) = self.place(text).map(|at| at + from) else {
            return &[];
        };
        match self.end_of(start) {
            Some(end) => &self.line[start..end],
            None => text_with_nul(self.line.get(start..).unwrap_or_default()).to_bytes(),
        }
    }

    /// `text` with its NUL.
    #[inline]
    fn line_text(&self, text: Text) -> LineText<'_> {
        let Some(start) = self.place(text) else {
            return c"".into();
        };
        match self.end_of(start) {
            Some(end) => LineText::new(&self.line[start..=end]),
            None => text_with_nul(self.line.get(start..).unwrap_or_default()).into(),
        }
    }

    /// The same text with its NUL.
    #[inline]
    fn cstr(&self, text: Text, from: usize) -> &CStr {
        self.place(text)
            .and_then(|at| self.line.get(at + from..))
            .map_or(c"", text_with_nul)
    }

    /// The first byte of `text`; 0 when it is empty.
    #[inline]
    fn first(&self, text: Text) -> u8 {
        let at = self.place(text);
        at.and_then(|at| self.line.get(at)).map_or(0, |byte| *byte)
    }

    /// The name that `++enc=` gives.
    #[must_use]
    pub fn forced_encoding(&self) -> Option<&CStr> {
        // Each value of a `++opt` ends in a NUL, so it can stand after the end of the first one.
        let at = usize::try_from(self.force_enc).ok().filter(|&at| at != 0)?;
        Some(self.cstr(Text::Cmd, at))
    }
}

/// How many bytes at the start of `text`, before its NUL, `skips` names.
#[inline]
fn leading(text: &[u8], skips: impl Fn(u8) -> bool) -> usize {
    text.iter()
        .position(|&byte| byte == 0 || !skips(byte))
        .unwrap_or_default()
}

/// One Ex command being executed: its record, the source its lines come from, and the stack of
/// conditionals of the command loop that runs it.
///
/// The numbers of the record are readable through `Deref`. There is no `DerefMut`: the parts of the text
/// change only through the methods here.
pub struct ExCommand<'a> {
    raw: &'a mut Exarg,
    source: Option<&'a dyn LineSource>,
    stack: Option<&'a mut ConditionalStack>,
}

impl Deref for ExCommand<'_> {
    type Target = Exarg;

    fn deref(&self) -> &Exarg {
        self.raw
    }
}

impl<'a> ExCommand<'a> {
    /// The command of `raw` whose further lines come from `source`.
    pub fn new(
        raw: &'a mut Exarg,
        source: Option<&'a dyn LineSource>,
        stack: Option<&'a mut ConditionalStack>,
    ) -> Self {
        Self { raw, source, stack }
    }

    /// Gives `raw` the command text `line`, whose argument starts at byte `arg_at`.
    /// Returns `None` when no NUL ends the argument.
    pub fn with_line(raw: &'a mut Exarg, line: Vec<u8>, arg_at: usize) -> Option<Self> {
        line.get(arg_at..)?.contains(&0).then(|| {
            raw.set_line(line, 0, None);
            raw.arg = Some(arg_at);
            Self::new(raw, None, None)
        })
    }

    /// The same command for a callee that takes it by value.
    pub fn reborrow(&mut self) -> ExCommand<'_> {
        ExCommand {
            raw: self.raw,
            source: self.source,
            stack: self.stack.as_deref_mut(),
        }
    }

    /// The same command in the command loop of `stack`.
    pub fn in_loop<'b>(&'b mut self, stack: &'b mut ConditionalStack) -> ExCommand<'b> {
        ExCommand {
            raw: self.raw,
            source: self.source,
            stack: Some(stack),
        }
    }

    /// The stack of the command loop that runs the command.
    #[inline]
    pub fn stack(&mut self) -> Option<&mut ConditionalStack> {
        self.stack.as_deref_mut()
    }

    /// The open conditionals of the command loop that runs this command.
    ///
    /// # Panics
    /// When no command loop runs it.
    #[inline]
    pub fn conditionals(&mut self) -> &mut ConditionalStack {
        self.stack().expect("a command loop runs the command")
    }

    /// The argument text, up to its NUL, and the open conditionals.
    ///
    /// # Panics
    /// When no command loop runs it.
    #[inline]
    pub fn argument_and_conditionals(&mut self) -> (LineText<'_>, &mut ConditionalStack) {
        let stack = self.stack.as_deref_mut();
        (
            self.raw.argument_text(),
            stack.expect("a command loop runs the command"),
        )
    }

    /// Calls `run` with this command in a command loop of its own.
    pub fn in_own_loop<R>(&mut self, run: impl FnOnce(&mut ExCommand<'_>) -> R) -> R {
        let mut stack = ConditionalStack::default();
        run(&mut self.in_loop(&mut stack))
    }

    /// Where the command reads the lines that belong to it; `None` when whatever needs more lines fails or
    /// asks the user.
    pub fn source(&self) -> Option<&'a dyn LineSource> {
        self.source
    }

    /// Whether the command is read from a script that is being sourced.
    pub fn reads_script(&self) -> bool {
        self.source
            .is_some_and(|source| source.kind() == SourceKind::Script)
    }

    /// The record itself, for a callee that still takes `exarg_T *`.
    pub fn as_mut_ptr(&mut self) -> *mut Exarg {
        self.raw
    }

    /// The argument text after the command name; empty when there is none.
    #[inline]
    pub fn arg(&self) -> &[u8] {
        self.bytes(Text::Arg, 0)
    }

    /// The command line from the command name on; empty when there is none.
    #[inline]
    pub fn cmd(&self) -> &[u8] {
        self.bytes(Text::Cmd, 0)
    }

    /// The command line from the command name on, with its NUL.
    #[inline]
    pub fn cmd_text(&self) -> LineText<'_> {
        self.raw.line_text(Text::Cmd)
    }

    /// The part of the command line before the command name: its range and modifiers. `None` when
    /// the command starts the line.
    pub fn text_before_cmd(&self) -> Option<&[u8]> {
        let len = self.raw.cmd?.checked_sub(self.raw.line_at)?;
        self.bytes(Text::Line, 0)
            .get(..len)
            .filter(|text| !text.is_empty())
    }

    /// The whole line that holds this command; empty when it is not known.
    #[inline]
    pub fn line(&self) -> &[u8] {
        self.bytes(Text::Line, 0)
    }

    /// The argument text with its NUL.
    #[inline]
    pub fn arg_cstr(&self) -> &CStr {
        self.cstr(Text::Arg, 0)
    }

    /// The `+cmd` that the command runs in the file it opens; `None` when there is none.
    pub fn plus_cmd(&self) -> Option<&CStr> {
        self.raw.plus_cmd.map(|command| match command {
            PlusCmd::InLine(at) => text_with_nul(&self.raw.line[at..]),
            PlusCmd::Constant(text) => text,
        })
    }

    /// The first byte of the argument; 0 when it is empty. Finding the end of the argument for
    /// [`ExCommand::arg`] costs more, and the parser looks at one byte many times per command.
    #[inline]
    pub fn first_of_arg(&self) -> u8 {
        self.first(Text::Arg)
    }

    /// The first byte of the command line from the command name on; 0 when it is empty.
    #[inline]
    pub fn first_of_cmd(&self) -> u8 {
        self.first(Text::Cmd)
    }

    /// Drops the bytes in front of the argument that `skips` names.
    #[inline]
    pub fn skip_in_arg(&mut self, skips: impl Fn(u8) -> bool) {
        if let Some(at) = &mut self.raw.arg {
            *at += leading(&self.raw.line[*at..], skips);
        }
    }

    /// Drops the bytes in front of the command name that `skips` names.
    #[inline]
    pub fn skip_in_cmd(&mut self, skips: impl Fn(u8) -> bool) {
        if let Some(at) = &mut self.raw.cmd {
            *at += leading(&self.raw.line[*at..], skips);
        }
    }

    /// Runs `run`, which may move along the argument, and puts the argument back where it was.
    pub fn restoring_arg<R>(&mut self, run: impl FnOnce(&mut Self) -> R) -> R {
        let typed = self.raw.arg;
        let result = run(self);
        self.raw.arg = typed;
        result
    }

    /// Runs `run` with `text`, which ends at its first NUL, in place of the argument. A next command that
    /// `run` finds in `text` is dropped, as `text` ends with the call.
    pub fn with_arg<R>(&mut self, text: &[u8], run: impl FnOnce(&mut Self) -> R) -> R {
        let at = self.raw.append(text);
        let typed = self.raw.arg.replace(at);
        let result = run(self);
        self.raw.arg = typed;
        self.raw.line.truncate(at);
        self.raw.next = self.raw.next.filter(|&next| next < at);
        for span in [&mut self.raw.text, &mut self.raw.rest] {
            if span.end >= at {
                *span = Span::NONE;
            }
        }
        result
    }

    /// Replaces the first byte of the command name, which tells `:snext` from `:next`.
    ///
    /// # Panics
    /// When there is no command name.
    pub fn set_cmd_byte(&mut self, byte: u8) {
        self.put(Text::Cmd, 0, byte);
    }

    /// Writes `byte` over byte `at` of `text`.
    fn put(&mut self, text: Text, at: usize, byte: u8) {
        assert!(at < self.bytes(text, 0).len(), "byte {at} is past the text");
        let at = self.raw.place(text).unwrap_or_default() + at;
        self.raw.line[at] = byte;
        if byte == 0 {
            self.raw.cut(at);
        }
    }

    /// The argument with its NUL; empty when there is none.
    fn arg_mut(&mut self) -> &mut [u8] {
        let len = self.arg().len();
        match self.raw.arg {
            Some(at) => &mut self.raw.line[at..=at + len],
            None => &mut [],
        }
    }

    /// Drops the first `count` bytes of the argument.
    ///
    /// # Panics
    /// When the argument is shorter than `count`.
    #[inline]
    pub fn advance_arg(&mut self, count: usize) {
        assert!(count <= self.arg().len());
        self.raw.arg = self.raw.arg.map(|at| at + count);
    }

    /// Lets `edit` change the bytes of the argument, with the NUL behind it. It may end the text
    /// earlier with a NUL of its own. The argument then starts as many bytes later as it says.
    ///
    /// # Panics
    /// When the last byte is no NUL any more or the argument would start after it.
    pub fn edit_arg<R>(&mut self, edit: impl FnOnce(&mut [u8]) -> (R, usize)) -> R {
        let text = self.arg_mut();
        let len = text.len();
        if len == 0 {
            return edit(&mut [0]).0;
        }
        let (result, count) = edit(text);
        assert!(text[len - 1] == 0 && count < len);
        let kept = text_with_nul(&text[count..]).count_bytes();
        self.raw.arg = self.raw.arg.map(|at| at + count);
        // What was before the argument may end in a NUL of its own now.
        if let Some(from) = self.raw.arg {
            self.raw.text = Span {
                from,
                end: from + kept,
            };
        }
        result
    }

    /// Makes the text `back` bytes before the argument the `+cmd` of the command.
    ///
    /// # Panics
    /// When that is before the command.
    pub fn set_plus_cmd_before_arg(&mut self, back: usize) {
        assert!(back <= self.arg_at());
        self.raw.plus_cmd = self.raw.arg.map(|at| PlusCmd::InLine(at - back));
    }

    /// Makes a text that is not part of the line, or `None` for none, the `+cmd` of the command.
    pub fn set_plus_cmd_constant(&mut self, text: Option<&'static CStr>) {
        self.raw.plus_cmd = text.map(PlusCmd::Constant);
    }

    /// Where the argument starts, counted from the start of the command.
    pub fn arg_at(&self) -> usize {
        self.raw.arg.unwrap_or_default() - self.raw.cmd.unwrap_or_default()
    }

    /// Stores what the `++opt` just before the argument asks for.
    pub fn set_file_option(&mut self, option: FileOption) {
        match option {
            FileOption::Binary(on) => self.raw.force_bin = if on { 1 } else { 2 },
            FileOption::ReadEdit => self.raw.read_edit = 1,
            FileOption::MakeParents => self.raw.mkdir_p = 1,
            FileOption::Format(kind) => self.raw.force_ff = i32::from(kind),
            FileOption::Encoding(back) => self.raw.force_enc = (self.arg_at() - back) as i32,
            FileOption::Bad(kind) => self.raw.bad_char = kind,
        }
    }

    /// The argument starts `at` bytes into the command line.
    ///
    /// # Panics
    /// When the command line is shorter than `at`.
    #[inline]
    pub fn set_arg_in_cmd(&mut self, at: usize) {
        assert!(at <= self.cmd().len());
        self.raw.arg = self.raw.cmd.map(|cmd| cmd + at);
    }

    /// Ends the argument before byte `at`, a separator; the command after it is next.
    ///
    /// # Panics
    /// When the argument has no byte `at`.
    pub fn end_arg_before_next(&mut self, at: usize) {
        self.put(Text::Arg, at, 0);
        self.raw.next = self.raw.arg.map(|arg| arg + at + 1);
    }

    /// Takes byte `at` out of the argument.
    ///
    /// # Panics
    /// When the argument has no byte `at`.
    pub fn drop_arg_byte(&mut self, at: usize) {
        self.arg_mut().copy_within(at + 1.., at);
        let start = self.raw.arg.unwrap_or_default();
        self.raw.shorten_text(start + at);
    }

    /// Ends the argument before the blanks at its end that no backslash or CTRL-V keeps.
    pub fn trim_arg_end(&mut self) {
        let text = self.arg_mut();
        if let Some((_, text)) = text.split_last_mut() {
            let len = text.len();
            reovim_base::text::clear_trailing_blanks(text);
            let blanks = text.iter().rev().take_while(|&&byte| byte == 0).count();
            if blanks != 0 {
                self.raw
                    .cut(self.raw.arg.unwrap_or_default() + len - blanks);
            }
        }
    }

    /// Takes the backslash in front of byte `at` of the argument out of the line, also one that is the last
    /// byte before the argument. False when there is none.
    pub fn drop_backslash_before(&mut self, at: usize) -> bool {
        let Some(before) = self.raw.arg.and_then(|arg| (arg + at).checked_sub(1)) else {
            return false;
        };
        if self.raw.line[before] != b'\\' {
            return false;
        }
        let end = self.raw.arg.unwrap_or_default() + self.arg().len();
        self.raw.line.copy_within(before + 1..=end, before);
        self.raw.shorten_text(before);
        true
    }

    /// Puts `text`, which holds no NUL, in place of the `cut` bytes at byte `at` of the argument. What is
    /// behind them, also the next command, moves along.
    ///
    /// # Panics
    /// When the argument has no such bytes.
    pub fn replace_in_arg(&mut self, at: usize, cut: usize, text: &[u8]) {
        let left = self.arg().len() - (at + cut);
        let Some(start) = self.raw.arg.map(|arg| arg + at) else {
            return;
        };
        self.raw
            .line
            .splice(start..start + cut, text.iter().copied());
        let len = start + text.len() + left - self.raw.line_at;
        let at = start - self.raw.line_at;
        self.raw.move_words(len, at, cut, text.len());
        self.raw.next = self.raw.next.map(|next| moved(next, cut, text.len()));
        self.raw.change(start, cut, text.len());
    }

    /// Makes `line` the line of the command and, from its start on, both the command and the argument.
    pub fn replace_line(&mut self, line: &[u8]) {
        let at = self.raw.append(line);
        self.raw.line_at = at;
        (self.raw.cmd, self.raw.arg) = (Some(at), Some(at));
        self.raw.words = None;
        self.raw.go_to_last(at);
    }

    /// Reports errors with `line` from now on and continues with the command at byte `next` of it: the
    /// handler read `line` itself.
    pub fn continue_in(&mut self, line: &[u8], next: usize) {
        let at = self.raw.append(line);
        self.raw.line_at = at;
        self.raw.next = Some(at + next);
    }

    /// Drops as many bytes in front of the next command, if there is one, as `blanks` counts.
    pub fn skip_before_next(&mut self, blanks: impl FnOnce(&[u8]) -> usize) {
        if let Some(at) = self.raw.next {
            let next = self.bytes(Text::Next, 0);
            self.raw.next = Some(at + blanks(next).min(next.len()));
        }
    }

    pub fn set_lines(&mut self, (line1, line2): (i32, i32)) {
        self.raw.line1 = line1;
        self.raw.line2 = line2;
    }

    pub fn set_append(&mut self) {
        self.raw.append = 1;
    }

    pub fn set_usefilter(&mut self) {
        self.raw.usefilter = 1;
    }

    /// How many `>` or `<` the command has.
    pub fn set_amount(&mut self, amount: i32) {
        self.raw.amount = amount;
    }

    /// The number of the line to go to in the file that the command opens.
    pub fn set_file_line(&mut self, line: i32) {
        self.raw.do_ecmd_lnum = line;
    }

    /// The start of the argument in the line, for a handler that still walks over it by address. Such a
    /// place is good until the line gets more text.
    pub fn arg_start(&mut self) -> *mut u8 {
        let at = self.raw.arg.unwrap_or_else(|| self.raw.append(b""));
        self.raw.line[at..].as_mut_ptr()
    }

    /// Ends a line in the argument at its byte `at`, a line break: a reader took what is before it.
    ///
    /// # Panics
    /// When there is no line break.
    pub fn end_arg_line(&mut self, at: usize) {
        let at = self.raw.arg.unwrap_or_default() + at;
        assert!(self.raw.line[at] == b'\n');
        self.raw.line[at] = 0;
        self.raw.cut(at);
    }

    /// Continues with the command `offset` bytes behind the start of the argument, also when lines before it
    /// were ended by [`ExCommand::end_arg_line`].
    ///
    /// # Panics
    /// When that is not in the line.
    pub fn set_next_behind_arg_lines(&mut self, offset: usize) {
        self.raw.next = self.raw.arg.map(|arg| {
            assert!(arg + offset < self.raw.line.len());
            arg + offset
        });
    }

    /// Whether the next command is an empty one.
    #[inline]
    pub fn at_end_of_line(&self) -> bool {
        self.has_next() && self.first(Text::Next) == 0
    }

    /// The text of the next command; `None` when there is none.
    pub fn next_text(&self) -> Option<&CStr> {
        self.has_next().then(|| self.cstr(Text::Next, 0))
    }

    /// Takes the text of the error that the handler left.
    pub fn take_error(&mut self) -> Option<Cow<'static, CStr>> {
        self.raw.error.take()
    }

    /// Drops the first `count` bytes of the argument and the words that end in them.
    ///
    /// # Panics
    /// When the argument is shorter than `count`.
    pub fn advance_arg_words(&mut self, count: usize) {
        self.advance_arg(count);
        self.raw.words_follow_argument();
    }

    /// Puts the start of the argument back to its first word, which a `+cmd` before it moved.
    pub fn restart_at_first_word(&mut self) {
        let words = self.raw.words.as_ref();
        if let Some(first) = words.and_then(|words| words.0.first()) {
            self.raw.arg = Some(self.raw.line_at + first.start);
        }
    }

    /// The line from word `at` of the argument on; empty when there is no such word.
    pub fn text_from_word(&self, at: usize) -> &CStr {
        let words = self.raw.words.as_ref();
        words
            .and_then(|words| words.0.get(at))
            .map_or(c"", |word| self.cstr(Text::Line, word.start))
    }

    /// Drops the first `count` bytes of the command line, and ends the text at each of `ends`: two
    /// places in the command line, the second not before the first.
    ///
    /// # Panics
    /// When the command line is shorter than `count` or does not reach `ends`.
    #[inline]
    pub fn advance_cmd(&mut self, count: usize, ends: Option<(usize, usize)>) {
        assert!(count <= self.cmd().len());
        if let Some((first, last)) = ends {
            self.put(Text::Cmd, last, 0);
            if first < last {
                self.put(Text::Cmd, first, 0);
            }
        }
        self.raw.cmd = self.raw.cmd.map(|at| at + count);
    }

    /// Writes `text`, which holds no NUL, over the start of the command line.
    ///
    /// # Panics
    /// When the command line is shorter than `text`.
    pub fn overwrite_cmd(&mut self, text: &[u8]) {
        for (at, &byte) in text.iter().enumerate() {
            self.put(Text::Cmd, at, byte);
        }
    }

    /// Runs `text` instead of the rest of the line.
    pub fn set_cmd_constant(&mut self, text: &'static CStr) {
        let at = self.raw.append(text.to_bytes());
        self.raw.cmd = Some(at);
        self.raw.stand_in = Some(at);
        self.raw.go_to_last(at);
    }

    /// Whether the command line is at byte `at` of the text that [`ExCommand::set_cmd_constant`] put
    /// there, which tells it from the same text typed.
    pub fn is_at_constant(&self, at: usize) -> bool {
        self.raw
            .stand_in
            .is_some_and(|start| self.raw.cmd == Some(start + at))
    }

    /// Continues with the command `offset` bytes into the command line, or with none.
    #[inline]
    pub fn set_next_in_cmd(&mut self, offset: Option<usize>) {
        self.raw.next = offset.and_then(|offset| {
            assert!(offset <= self.cmd().len());
            Some(self.raw.cmd? + offset)
        });
    }

    /// Ends the argument before byte `at` and returns the text that followed that byte.
    ///
    /// # Panics
    /// When the argument has no byte `at`.
    pub fn split_arg_at(&mut self, at: usize) -> &[u8] {
        self.put(Text::Arg, at, 0);
        self.bytes(Text::Arg, at + 1)
    }

    /// Continues with the command `offset` bytes into the text [`ExCommand::split_arg_at`]
    /// returned, or with none.
    pub fn set_next_after_split(&mut self, offset: Option<usize>) {
        let tail = self.raw.arg.map(|arg| arg + self.arg().len() + 1);
        self.raw.next = offset.and_then(|offset| Some(tail? + offset));
    }

    /// Continues with the command `offset` bytes into the argument, or with none.
    pub fn set_next_in_arg(&mut self, offset: Option<usize>) {
        self.raw.next = offset.and_then(|offset| {
            assert!(offset <= self.arg().len());
            Some(self.raw.arg? + offset)
        });
    }

    /// Takes the first line of the text after this command; the command after that line is next.
    /// `None` when no command follows.
    pub fn take_next_line(&mut self) -> Option<Vec<u8>> {
        let next = self.raw.next?;
        let text = self.bytes(Text::Next, 0);
        let end = text.iter().position(|&byte| byte == b'\n');
        let line = text[..end.unwrap_or(text.len())].to_vec();
        self.raw.next = end.map(|end| next + end + 1);
        Some(line)
    }

    /// Reports `message` when the handler returns.
    pub fn set_error(&mut self, message: &'static CStr) {
        self.raw.error = Some(Cow::Borrowed(message));
    }

    /// Reports the text a callee returned, or nothing.
    pub fn set_error_text(&mut self, message: Option<Cow<'static, CStr>>) {
        self.raw.error = message;
    }

    pub fn set_line1(&mut self, line: i32) {
        self.raw.line1 = line;
    }

    pub fn set_line2(&mut self, line: i32) {
        self.raw.line2 = line;
    }

    pub fn set_addr_count(&mut self, count: i32) {
        self.raw.addr_count = count;
    }

    pub fn set_skip(&mut self, skip: i32) {
        self.raw.skip = skip;
    }

    pub fn set_forceit(&mut self, forceit: i32) {
        self.raw.forceit = forceit;
    }

    pub fn set_argt(&mut self, argt: u32) {
        self.raw.argt = argt;
    }

    pub fn set_regname(&mut self, regname: i32) {
        self.raw.regname = regname;
    }

    /// Adds the print flags in `flags` to those the command has.
    pub fn add_flags(&mut self, flags: i32) {
        self.raw.flags |= flags;
    }

    pub fn set_flags(&mut self, flags: i32) {
        self.raw.flags = flags;
    }

    pub fn set_cmdidx(&mut self, cmdidx: i32) {
        self.raw.cmdidx = cmdidx;
    }

    /// Which user command it is.
    pub fn set_user_index(&mut self, index: i32) {
        self.raw.useridx = index;
    }

    /// What the addresses in front of the command count.
    pub fn set_addr_type(&mut self, domain: i32) {
        self.raw.addr_type = domain;
    }
}

/// How the command parser reads one address.
pub struct AddressRequest {
    /// The command it is for; 'diffanchors' has addresses without a command.
    pub command: Option<i32>,
    pub domain: i32,
    /// Only find its end.
    pub skip: bool,
    /// A search gives no messages.
    pub silent: bool,
    /// A mark that ends the text may be in another file.
    pub to_other_file: bool,
    /// Which address of the command it is, from 1.
    pub count: i32,
}

/// What a `++opt` of a command asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileOption {
    /// `++bin` or `++nobin`.
    Binary(bool),
    /// `++edit`
    ReadEdit,
    /// `++p`
    MakeParents,
    /// `++ff`: the first letter of the name.
    Format(u8),
    /// `++enc`: how many bytes before the argument that follows the name starts.
    Encoding(usize),
    /// `++bad`: the replacement, or a negative number for "keep" and "drop".
    Bad(i32),
}

/// Where the pattern of a `:vimgrep` or `:filter` is in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VimgrepPattern {
    pub start: usize,
    pub end: usize,
    /// The first byte after the pattern, its delimiter and its flags.
    pub next: usize,
    pub flags: i32,
}
