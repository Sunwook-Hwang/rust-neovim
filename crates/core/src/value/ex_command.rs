//! The Ex command a handler runs for: `exarg_T` behind a borrow, with its text as slices.
use super::abi_types::{Exarg, Text};
use core::{ffi::CStr, marker::PhantomData, ops::Deref, ptr};
use std::borrow::Cow;

/// One Ex command being executed.
///
/// The scalar fields and raw text pointers of the C record are readable through `Deref`. There is
/// no `DerefMut`: `arg` and `cmd` can only move along the text they already point to, so the slices
/// from [`ExCommand::arg`] and [`ExCommand::cmd`] stay inside a NUL-terminated line.
///
/// It is passed as the `exarg_T *` it holds, so a C entry point can take it by value; the C caller then
/// owes what [`ExCommand::new`] asks for.
#[repr(transparent)]
pub struct ExCommand<'a> {
    raw: &'a mut Exarg,
    text: PhantomData<&'a mut [u8]>,
}

impl Deref for ExCommand<'_> {
    type Target = Exarg;

    fn deref(&self) -> &Exarg {
        self.raw
    }
}

impl<'a> ExCommand<'a> {
    /// Borrows the record that `do_one_cmd` hands to a command handler.
    ///
    /// # Safety
    /// While the result lives, `raw` is accessed only through it and [`ExCommand::as_mut_ptr`].
    /// Its `arg`, `cmd` and `nextcmd` are each null or point into writable NUL-terminated text that
    /// stays allocated for `'a`; its `do_ecmd_cmd` is such text too, or a constant. Its `cmdlinep` is null, or points to null or to the start of the line
    /// that holds `cmd`. Its `cstack` is null or the `ConditionalStack` of the command loop that runs
    /// the command, which is there for `'a`.
    pub unsafe fn new(raw: &'a mut Exarg) -> Self {
        Self {
            raw,
            text: PhantomData,
        }
    }

    /// Points `raw` at the command text `line`, whose argument starts at byte `arg_at`.
    /// Returns `None` when no NUL ends the argument.
    pub fn with_line(raw: &'a mut Exarg, line: &'a mut [u8], arg_at: usize) -> Option<Self> {
        line.get(arg_at..)?.contains(&0).then(|| {
            raw.cmd = line.as_mut_ptr();
            raw.arg = raw.cmd.wrapping_add(arg_at);
            raw.nextcmd = ptr::null_mut();
            raw.do_ecmd_cmd = ptr::null_mut();
            raw.cmdlinep = ptr::null_mut();
            raw.cstack = ptr::null_mut();
            raw.set_words(&[], None);
            Self {
                raw,
                text: PhantomData,
            }
        })
    }

    /// The same command for a callee that takes it by value.
    pub fn reborrow(&mut self) -> ExCommand<'_> {
        ExCommand {
            raw: self.raw,
            text: PhantomData,
        }
    }

    /// The record for a callee that still takes `exarg_T *`.
    pub fn as_mut_ptr(&mut self) -> *mut Exarg {
        self.raw
    }

    /// The argument text after the command name; empty when there is none.
    pub fn arg(&self) -> &[u8] {
        self.text(Text::Arg, 0)
    }

    /// The command line from the command name on; empty when there is none.
    pub fn cmd(&self) -> &[u8] {
        self.text(Text::Cmd, 0)
    }

    /// The command line from the command name on, with its NUL.
    pub fn cmd_cstr(&self) -> &CStr {
        self.cstr(Text::Cmd, 0)
    }

    /// The part of the command line before the command name: its range and modifiers. `None` when
    /// the command starts the line.
    pub fn text_before_cmd(&self) -> Option<&[u8]> {
        let line = self.raw.start(Text::Line);
        let len = self.raw.cmd.addr().checked_sub(line.addr())?;
        self.text(Text::Line, 0)
            .get(..len)
            .filter(|text| !text.is_empty())
    }

    /// The whole line that holds this command; empty when it is not known.
    pub fn line(&self) -> &[u8] {
        self.text(Text::Line, 0)
    }

    /// The argument text with its NUL.
    pub fn arg_cstr(&self) -> &CStr {
        self.cstr(Text::Arg, 0)
    }

    /// The `+cmd` that the command runs in the file it opens; `None` when there is none.
    pub fn plus_cmd(&self) -> Option<&CStr> {
        (!self.raw.do_ecmd_cmd.is_null()).then(|| self.cstr(Text::PlusCmd, 0))
    }

    fn text(&self, text: Text, from: usize) -> &[u8] {
        self.cstr(text, from).to_bytes()
    }

    /// `text` from byte `from` on; `from` is at most one past a NUL that [`ExCommand::put`] wrote.
    fn cstr(&self, text: Text, from: usize) -> &CStr {
        let start = self.raw.start(text).cast_const();
        if start.is_null() {
            return c"";
        }
        let text = start.wrapping_add(from);
        let (cmd, end) = (self.raw.cmd.cast_const(), self.raw.line_end.cast_const());
        let known = (cmd..=end)
            .contains(&text)
            .then(|| end.addr() - text.addr());
        // SAFETY: Both constructors require `arg`, `cmd`, `nextcmd` and `do_ecmd_cmd` to be
        // NUL-terminated for `'a`, a handler leaves such an `errmsg`, and every method that changes them stays at or before that NUL. `line_end` is the
        // NUL of the text that starts at `cmd`.
        unsafe {
            let len = known.unwrap_or_else(|| CStr::from_ptr(text.cast()).count_bytes());
            CStr::from_bytes_with_nul_unchecked(core::slice::from_raw_parts(text, len + 1))
        }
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

    #[inline]
    fn first(&self, text: Text) -> u8 {
        // SAFETY: As for `cstr`: the text is null or ends in a NUL, so that it has a first byte.
        unsafe { self.raw.start(text).as_ref() }.map_or(0, |byte| *byte)
    }

    /// Drops the bytes in front of the argument that `skips` names.
    #[inline]
    pub fn skip_in_arg(&mut self, skips: impl Fn(u8) -> bool) {
        loop {
            let byte = self.first_of_arg();
            if byte == 0 || !skips(byte) {
                return;
            }
            self.raw.arg = self.raw.arg.wrapping_add(1);
        }
    }

    /// Drops the bytes in front of the command name that `skips` names.
    #[inline]
    pub fn skip_in_cmd(&mut self, skips: impl Fn(u8) -> bool) {
        loop {
            let byte = self.first_of_cmd();
            if byte == 0 || !skips(byte) {
                return;
            }
            self.raw.cmd = self.raw.cmd.wrapping_add(1);
        }
    }

    /// Runs `run`, which may move along the argument, and puts the argument back where it was.
    pub fn restoring_arg<R>(&mut self, run: impl FnOnce(&mut Self) -> R) -> R {
        let typed = self.raw.arg;
        let result = run(self);
        self.raw.arg = typed;
        result
    }

    /// Runs `run` with `text`, which ends in a NUL, in place of the argument. A next command that
    /// `run` finds in `text` is dropped, as `text` ends with the call.
    ///
    /// # Panics
    /// When `text` holds no NUL.
    pub fn with_arg<R>(&mut self, text: &mut [u8], run: impl FnOnce(&mut Self) -> R) -> R {
        assert!(text.contains(&0));
        let typed = core::mem::replace(&mut self.raw.arg, text.as_mut_ptr());
        let result = run(self);
        self.raw.arg = typed;
        if text.as_ptr_range().contains(&self.raw.nextcmd.cast_const()) {
            self.raw.nextcmd = ptr::null_mut();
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
        if byte == 0 {
            // The text ends here now.
            self.raw.line_end = ptr::null_mut();
        }
        let bytes = self.text_mut(text);
        assert!(at + 1 < bytes.len(), "byte {at} is past the text");
        bytes[at] = byte;
    }

    /// The text with its NUL; empty when there is none.
    fn text_mut(&mut self, text: Text) -> &mut [u8] {
        let len = self.text(text, 0).len() + 1;
        let start = self.raw.start(text);
        if start.is_null() {
            return &mut [];
        }
        // SAFETY: Each text is writable up to and with its NUL, and only `self` refers to it.
        unsafe { core::slice::from_raw_parts_mut(start, len) }
    }

    /// Drops the first `count` bytes of the argument.
    ///
    /// # Panics
    /// When the argument is shorter than `count`.
    pub fn advance_arg(&mut self, count: usize) {
        assert!(count <= self.arg().len());
        self.raw.arg = self.raw.arg.wrapping_add(count);
    }

    /// Lets `edit` change the bytes of the argument, with the NUL behind it. It may end the text
    /// earlier with a NUL of its own. The argument then starts as many bytes later as it says.
    ///
    /// # Panics
    /// When the last byte is no NUL any more or the argument would start after it.
    pub fn edit_arg<R>(&mut self, edit: impl FnOnce(&mut [u8]) -> (R, usize)) -> R {
        let text = self.text_mut(Text::Arg);
        let len = text.len();
        if len == 0 {
            return edit(&mut [0]).0;
        }
        let (result, count) = edit(text);
        assert!(text[len - 1] == 0 && count < len);
        self.raw.line_end = ptr::null_mut();
        self.raw.arg = self.raw.arg.wrapping_add(count);
        result
    }

    /// Makes the text `back` bytes before the argument the `+cmd` of the command.
    ///
    /// # Panics
    /// When that is before the command.
    pub fn set_plus_cmd_before_arg(&mut self, back: usize) {
        assert!(back <= self.arg_at());
        self.raw.do_ecmd_cmd = self.raw.arg.wrapping_sub(back);
    }

    /// Makes a text that is not part of the line, or null for none, the `+cmd` of the command.
    pub fn set_plus_cmd_constant(&mut self, text: Option<&'static CStr>) {
        self.raw.do_ecmd_cmd = text.map_or(ptr::null_mut(), |text| text.as_ptr().cast_mut().cast());
    }

    /// Where the argument starts, counted from the start of the command.
    fn arg_at(&self) -> usize {
        self.raw.arg.addr() - self.raw.cmd.addr()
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
    pub fn set_arg_in_cmd(&mut self, at: usize) {
        assert!(at <= self.cmd().len());
        self.raw.arg = self.raw.cmd.wrapping_add(at);
    }

    /// Ends the argument before byte `at`, a separator; the command after it is next. Returns the
    /// NUL that ends the line, or null when it is not known.
    ///
    /// # Panics
    /// When the argument has no byte `at`.
    pub fn end_arg_before_next(&mut self, at: usize) -> *mut u8 {
        let line_end = self.raw.line_end;
        self.put(Text::Arg, at, 0);
        self.raw.nextcmd = self.raw.arg.wrapping_add(at + 1);
        line_end
    }

    /// Takes byte `at` out of the argument.
    ///
    /// # Panics
    /// When the argument has no byte `at`.
    pub fn drop_arg_byte(&mut self, at: usize) {
        self.text_mut(Text::Arg).copy_within(at + 1.., at);
        if !self.raw.line_end.is_null() {
            self.raw.line_end = self.raw.line_end.wrapping_sub(1);
        }
    }

    /// Drops as many bytes in front of the next command, if there is one, as `blanks` counts.
    pub fn skip_before_next(&mut self, blanks: impl FnOnce(&[u8]) -> usize) {
        if !self.raw.nextcmd.is_null() {
            let next = self.text(Text::Next, 0);
            let count = blanks(next).min(next.len());
            self.raw.nextcmd = self.raw.nextcmd.wrapping_add(count);
        }
    }

    pub fn set_lines(&mut self, (line1, line2): (i32, i32)) {
        self.raw.line1 = line1;
        self.raw.line2 = line2;
    }

    /// Puts the command in the command loop of `stack` and gives the stack it had.
    pub fn replace_stack(&mut self, stack: *mut core::ffi::c_void) -> *mut core::ffi::c_void {
        core::mem::replace(&mut self.raw.cstack, stack)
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

    /// Whether the next command is an empty one.
    pub fn at_end_of_line(&self) -> bool {
        !self.raw.nextcmd.is_null() && self.text(Text::Next, 0).is_empty()
    }

    /// Where the line of the command starts.
    pub fn line_start(&self) -> *const u8 {
        self.raw.start(Text::Line)
    }

    /// Takes the text of the error that the handler left.
    pub fn take_error(&mut self) -> Option<Cow<'static, CStr>> {
        let text = (!self.raw.errmsg.is_null()).then(|| self.cstr(Text::Error, 0).to_owned());
        self.raw.errmsg = ptr::null_mut();
        text.map(Cow::Owned)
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
        let first = self.words().and_then(|mut words| words.next());
        if let Some(start) = first.map(<[u8]>::as_ptr) {
            self.raw.arg = start.cast_mut();
        }
    }

    /// The line from word `at` of the argument on; empty when there is no such word.
    pub fn text_from_word(&self, at: usize) -> &CStr {
        let line = self.raw.start(Text::Line).cast_const();
        let word = self.words().and_then(|mut words| words.nth(at));
        word.map_or(c"", |word| {
            self.cstr(Text::Line, word.as_ptr().addr() - line.addr())
        })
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
            let line_end = self.raw.line_end;
            self.put(Text::Cmd, last, 0);
            if first < last {
                self.put(Text::Cmd, first, 0);
            }
            if last < count {
                self.raw.line_end = line_end;
            }
        }
        self.raw.cmd = self.raw.cmd.wrapping_add(count);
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

    /// Runs `text` instead of the rest of the line. Nothing can write into it: it must be a command
    /// without argument whose name stays.
    pub fn set_cmd_constant(&mut self, text: &'static CStr) {
        self.raw.cmd = text.as_ptr().cast_mut().cast();
        self.raw.line_end = ptr::null_mut();
    }

    /// Continues with the command `offset` bytes into the command line, or with none.
    pub fn set_next_in_cmd(&mut self, offset: Option<usize>) {
        self.raw.nextcmd = offset.map_or(ptr::null_mut(), |offset| {
            assert!(offset <= self.cmd().len());
            self.raw.cmd.wrapping_add(offset)
        });
    }

    /// Ends the argument before byte `at` and returns the text that followed that byte.
    ///
    /// # Panics
    /// When the argument has no byte `at`.
    pub fn split_arg_at(&mut self, at: usize) -> &[u8] {
        self.put(Text::Arg, at, 0);
        self.text(Text::Arg, at + 1)
    }

    /// Continues with the command `offset` bytes into the text [`ExCommand::split_arg_at`]
    /// returned, or with none.
    pub fn set_next_after_split(&mut self, offset: Option<usize>) {
        let tail = self.raw.arg.wrapping_add(self.arg().len() + 1);
        self.raw.nextcmd = offset.map_or(ptr::null_mut(), |offset| tail.wrapping_add(offset));
    }

    /// Continues with the command `offset` bytes into the argument, or with none.
    pub fn set_next_in_arg(&mut self, offset: Option<usize>) {
        self.raw.nextcmd = offset.map_or(ptr::null_mut(), |offset| {
            assert!(offset <= self.arg().len());
            self.raw.arg.wrapping_add(offset)
        });
    }

    /// Takes the first line of the text after this command; the command after that line is next.
    /// `None` when no command follows.
    pub fn take_next_line(&mut self) -> Option<Vec<u8>> {
        let next = self.raw.nextcmd;
        if next.is_null() {
            return None;
        }
        let text = self.text(Text::Next, 0);
        let end = text.iter().position(|&byte| byte == b'\n');
        let line = text[..end.unwrap_or(text.len())].to_vec();
        self.raw.nextcmd = end.map_or(ptr::null_mut(), |end| next.wrapping_add(end + 1));
        Some(line)
    }

    /// Reports `message` when the handler returns.
    pub fn set_error(&mut self, message: &'static CStr) {
        self.raw.errmsg = message.as_ptr().cast_mut().cast();
    }

    /// Reports the text a callee returned, or nothing for null.
    pub fn set_error_ptr(&mut self, message: *mut u8) {
        self.raw.errmsg = message;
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
