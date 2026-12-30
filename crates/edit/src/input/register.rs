//! `register.c`: which register a name stands for, and how text gets into and out of it. The table
//! itself is `reovim_base::registers`.
pub mod controller;
pub mod put;
pub mod retired;
use crate::input::buffer::OperatorArguments;
use crate::value::List;
pub use crate::value::abi_types::YankRegister;
use crate::value::event::EventScope;
use core::{
    array,
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::command_text::EnteredText;
use reovim_base::heap_text::HeapText;
use reovim_base::{
    registers::{self, Slot},
    yank_register::RegisterLine,
};
use reovim_state::typed_refs::{buf, win};
use std::{borrow::Cow, rc::Rc};

/// The bytes of `segment` as a register keeps them: a NUL is a `\n`. The `missing` bytes of a
/// character that the end of the text cut off are kept as NULs.
fn build_str_to_reg_line(segment: &[u8], missing: usize) -> Cow<'_, [u8]> {
    if missing == 0 && memchr::memchr(0, segment).is_none() {
        return Cow::Borrowed(segment);
    }
    let mut line = Vec::with_capacity(segment.len() + missing);
    line.extend(
        segment
            .iter()
            .map(|&byte| if byte == 0 { b'\n' } else { byte }),
    );
    line.resize(segment.len() + missing, b'\n');
    Cow::Owned(line)
}

/// How many bytes the last character of `line` lacks when the end of the text cut it off, by its
/// lead byte.
fn missing_bytes(line: &[u8]) -> usize {
    let tail = &line[line.len().saturating_sub(5)..];
    tail.iter()
        .rposition(|&byte| byte & 0xc0 != 0x80)
        .map_or(0, |lead| {
            let there = tail.len() - lead;
            crate::utf8::byte_length_slice(&tail[lead..]).saturating_sub(there)
        })
}

/// The register `lines` as one text: a `\n` between them, and after the last one when `linewise`.
fn joined_register_lines<'a>(
    lines: impl ExactSizeIterator<Item = &'a [u8]> + Clone,
    linewise: bool,
) -> HeapText {
    let count = lines.len();
    let length: usize = lines.clone().map(|line| line.len() + 1).sum();
    if length > 128 * count {
        // Long lines are copied and looked at for a NUL in one pass.
        let mut parts: Vec<&[u8]> = lines.flat_map(|line| [line, b"\n"]).collect();
        if !linewise {
            parts.pop();
        }
        return HeapText::concat(&parts);
    }
    // And a place for the NUL behind it.
    let mut text = Vec::with_capacity(length + 1);
    for line in lines {
        text.extend_from_slice(line);
        text.push(b'\n');
    }
    if !linewise {
        text.pop();
    }
    text.into()
}

const MAX_EXPR_EVAL_DEPTH: i32 = 10;

/// Owned NUL-terminated expression register (`"=`) buffer, replacing the raw `expr_line`
/// `SyncCell<*mut u8>` global and its manual `xrealloc`/`xfree` management.
struct ExprLineBuffer {
    bytes: Option<Vec<u8>>,
}

impl ExprLineBuffer {
    const fn new() -> Self {
        Self { bytes: None }
    }

    fn set(&mut self, content: Option<&[u8]>) {
        self.bytes = content.map(|s| {
            let mut v = Vec::with_capacity(s.len() + 1);
            v.extend_from_slice(s);
            v.push(0);
            v
        });
    }

    fn take_entered(&mut self, text: &EnteredText) {
        let buf = self.bytes.get_or_insert_default();
        buf.clear();
        buf.extend_from_slice(text.bytes());
        buf.push(0);
    }

    fn write(&mut self, text: &[u8], append: bool) {
        if append && let Some(buf) = self.bytes.as_mut() {
            if buf.last() == Some(&0) {
                buf.pop();
            }
            buf.extend_from_slice(text);
            buf.push(0);
            return;
        }
        self.set(Some(text));
    }

    fn as_bytes(&self) -> Option<&[u8]> {
        self.bytes
            .as_deref()
            .map(|b| &b[..b.len().saturating_sub(1)])
    }

    fn as_cstr(&self) -> Option<&CStr> {
        self.bytes
            .as_deref()
            .and_then(|b| CStr::from_bytes_until_nul(b).ok())
    }
}

/// Safe Rust runtime state for register execution, macro recording, expression recursion,
/// expression register buffer, and `TextYankPost` re-entrancy.
struct RegisterRuntimeState {
    last_executed: Cell<i32>,
    recording_name: Cell<i32>,
    expr_depth: Cell<i32>,
    yank_post_active: Cell<bool>,
    expr_line: RefCell<ExprLineBuffer>,
}

impl RegisterRuntimeState {
    const fn new() -> Self {
        Self {
            last_executed: Cell::new(0),
            recording_name: Cell::new(0),
            expr_depth: Cell::new(0),
            yank_post_active: Cell::new(false),
            expr_line: RefCell::new(ExprLineBuffer::new()),
        }
    }
}

pub(super) fn with_expr_line_cstr<R>(f: impl FnOnce(Option<&CStr>) -> R) -> R {
    REG_STATE.with(|s| f(s.expr_line.borrow().as_cstr()))
}

std::thread_local! {
    static REG_STATE: RegisterRuntimeState = const { RegisterRuntimeState::new() };
}

/// Unwind-safe RAII depth guard for `=` expression register evaluation (max depth 10).
struct ExprDepthGuard;

impl ExprDepthGuard {
    fn try_enter() -> Option<Self> {
        REG_STATE.with(|s| {
            let depth = s.expr_depth.get();
            if depth >= MAX_EXPR_EVAL_DEPTH {
                None
            } else {
                s.expr_depth.set(depth + 1);
                Some(Self)
            }
        })
    }
}

impl Drop for ExprDepthGuard {
    fn drop(&mut self) {
        REG_STATE.with(|s| s.expr_depth.set(s.expr_depth.get() - 1));
    }
}

/// Unwind-safe RAII re-entrancy guard for `TextYankPost` autocommand dispatch.
pub(super) struct YankPostGuard;

impl YankPostGuard {
    pub(super) fn try_enter() -> Option<Self> {
        REG_STATE.with(|s| {
            if s.yank_post_active.replace(true) {
                None
            } else {
                Some(Self)
            }
        })
    }
}

impl Drop for YankPostGuard {
    fn drop(&mut self) {
        REG_STATE.with(|s| s.yank_post_active.set(false));
    }
}

/// Takes the text out of `value`, which has none afterwards; `EMPTY` when it had none.
pub(super) fn taken_text(value: &mut crate::value::Value) -> RegisterLine {
    let text = value.take_text();
    text.map_or(RegisterLine::EMPTY, |text| {
        RegisterLine::new(text.to_bytes())
    })
}

pub(crate) mod host {
    use super::*;

    pub(crate) fn recording_event(entering: bool) {
        crate::input::os::os_hf::apply_event(retired::RECORDING_EVENTS[usize::from(!entering)]);
    }
    /// The word at the cursor that `flags` (`FIND_IDENT` 1, `FIND_STRING` 2) ask for.
    pub(crate) fn cursor_identifier(flags: i32) -> Option<RegisterLine> {
        crate::value::normal_mode::ident::ident_under_cursor(flags)
            .map(|(text, _)| RegisterLine::new(&text))
    }
    pub(crate) fn evaluate(expression: &CStr) -> Option<RegisterLine> {
        let value = crate::input::digraph::evaluate_string(expression, true, false)?;
        Some(RegisterLine::new(value.as_bytes()))
    }
    pub(crate) fn file_name_at_cursor(expand: bool) -> Option<RegisterLine> {
        let options = 1 | 4 | if expand { 2 } else { 0 };
        let (name, _) = retired::file_name_at_cursor(options, 1);
        name.map(|name| RegisterLine::new(name.to_bytes()))
    }
    /// The name of the alternate file; `None`, with an error when `errors`, when there is none.
    pub(crate) fn alternate_filename(errors: bool) -> Option<RegisterLine> {
        crate::value::window::alternate_file_name(errors)
            .map(|name| RegisterLine::new(name.to_bytes()))
    }
    pub(crate) fn set_search_pattern(text: &[u8]) {
        let pattern = &text[..memchr::memchr(0, text).unwrap_or(text.len())];
        crate::search::patterns::set_last_search_pat(pattern, 0, true, true);
    }
    /// The number of the buffer whose name matches; -1, with an error, when there is not one.
    pub(crate) fn buffer_by_pattern(pattern: &[u8]) -> i32 {
        crate::value::window::buflist_findpat(pattern, pattern.len(), true, false, false)
    }
    pub(crate) fn paste_in_cmdline(text: &CStr, literal: bool) {
        crate::completion::reovim_cmdline_paste_str(text, literal);
    }
    pub(crate) use crate::value::mbyte::string_cells as cells;
    #[inline]
    pub(crate) fn character_cells(text: &[u8]) -> i32 {
        crate::value::mbyte::with_width_table(|table| {
            crate::unicode::bounded_cells_slice(text, table, crate::utf8proc::unicode_property_bits)
        })
    }
    pub(crate) use crate::message::reovim_emsg_invreg as invalid_register;
    pub(crate) use crate::value::window::reovim_buflist_findnr as buffer_number;
    #[inline]
    pub(crate) fn missing_buffer(number: i32) {
        crate::message::semsg_fmt(
            reovim_base::errors::E_NOBUFNR,
            &[crate::message::FormatArg::Signed(i64::from(number))],
        );
    }
    #[inline]
    pub(crate) fn execution_error(kind: i32) {
        crate::message::emsg_cstr(match kind {
            0 => c"E748: No previously used register",
            1 => reovim_base::errors::E_NOLASTCMD,
            2 => reovim_base::errors::E_NOINSTEXT,
            _ => reovim_base::errors::E_NOPREVRE,
        });
    }
    pub(crate) use crate::command::ex_cmds_retired::retired_check_fname as check_filename;
    pub(crate) use crate::input::prompt::external_messages as ui_messages;
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as show_mode;
    pub(crate) fn cursor_line() -> RegisterLine {
        let window = crate::value::window::host::curwin_live().expect("live curwin");
        let line = window.read(win::CURSOR).line;
        let buffer = window.buffer().expect("live w_buffer");
        crate::storage::memline::with_stored_line(buffer, line, RegisterLine::new)
    }
    pub(crate) use crate::storage::change::delete_characters;
    pub(crate) use crate::storage::undo::reovim_undo_save_cursor as save_cursor;
    /// How many characters, with what is composed to them, `text` has.
    pub(crate) fn character_count(text: &CStr) -> i32 {
        let mut rest = text.to_bytes_with_nul();
        let arabic = reovim_base::live_state::arabic_shaping();
        let mut count = 0;
        while rest.len() > 1 {
            rest = &rest[crate::cursor::cluster_len_in_cstr(rest, 0, arabic)..];
            count += 1;
        }
        count
    }
}

/// Resolve an automatic (`-1`) register motion type for `str_to_reg` from the input slice and list flag.
fn resolve_str_to_reg_motion(motion: i32, list: bool, text: &[u8]) -> i32 {
    if motion != -1 {
        return motion;
    }
    if list || matches!(text.last(), Some(10 | 13)) {
        1
    } else {
        0
    }
}

/// Compute the final `(motion, count)` for `finish_yankreg_from_object` after checking whether the
/// last line in the register is empty.
fn finish_yankreg_plan(
    motion: i32,
    count: usize,
    last_line_empty: bool,
    clipboard_adjust: bool,
) -> (i32, usize) {
    if count > 0 && last_line_empty {
        if motion != 0 {
            let new_count = if motion == -1 || clipboard_adjust {
                count - 1
            } else {
                count
            };
            let new_motion = if motion == -1 { 1 } else { motion };
            return (new_motion, new_count);
        }
    } else if motion == -1 {
        return (0, count);
    }
    (motion, count)
}

/// Return true if `name` is a special read-only/blackhole register whose `getregtype` is charwise.
fn is_charwise_special_reg(name: i32) -> bool {
    matches!(name, 37 | 35 | 61 | 58 | 47 | 46 | 6 | 16 | 23 | 1 | 95)
}

fn name(slot: Option<Slot>) -> u8 {
    slot.map_or(b'"', Slot::name)
}

pub fn set_expression(text: Option<&[u8]>) {
    REG_STATE.with(|s| s.expr_line.borrow_mut().set(text));
}

/// Asks for the expression of `"=`. The result is `=`, or 0 when the user gave up.
pub fn reovim_get_expr_register() -> i32 {
    let Some(line) = crate::completion::boundary::enter_command_line(i32::from(b'=')) else {
        return 0;
    };
    if !line.is_empty() {
        REG_STATE.with(|s| s.expr_line.borrow_mut().take_entered(&line));
    }
    i32::from(b'=')
}

/// The value of the expression of `"=`; its text when it is already being evaluated ten times.
pub(crate) fn expression_result() -> Option<RegisterLine> {
    let text = REG_STATE.with(|s| s.expr_line.borrow().as_cstr().map(CStr::to_owned))?;
    let Some(_guard) = ExprDepthGuard::try_enter() else {
        return Some(RegisterLine::new(text.to_bytes()));
    };
    host::evaluate(&text)
}

pub(super) fn expression_source() -> Option<RegisterLine> {
    REG_STATE.with(|s| s.expr_line.borrow().as_bytes().map(RegisterLine::new))
}

/// Classify whether `register` is a valid yank register name for reading or writing.
fn is_valid_yank_register(register: i32, writing: bool) -> bool {
    matches!(register, 48..=57 | 65..=90 | 97..=122 | 35 | 34 | 45 | 95 | 42 | 43)
        || (!writing && matches!(register, 47 | 46 | 37 | 58 | 61))
}

/// Parse a Vim register type string (`""`, `"v"`, `"c"`, `"V"`, `"l"`, `"b"`, `"\x16"`, `"b10"`, ...)
/// into `(motion, width)` where `motion` is `-1` (auto), `0` (charwise), `1` (linewise), or `2` (blockwise).
pub fn parse_yankreg_type(regtype: &[u8]) -> Option<(i32, i32)> {
    let first = regtype.first().copied().unwrap_or(0);
    let motion = match first {
        0 => -1,
        b'v' | b'c' => 0,
        b'V' | b'l' => 1,
        b'b' | 22 => 2,
        _ => return None,
    };
    let mut width = 0i32;
    if regtype.len() > 1 {
        if motion != 2 {
            return None;
        }
        let digits = &regtype[1..];
        if !digits.iter().all(u8::is_ascii_digit) {
            return None;
        }
        let mut value: i64 = 0;
        for &b in digits {
            value = value.saturating_mul(10).saturating_add(i64::from(b - b'0'));
            if value > i64::from(i32::MAX) {
                value = i64::from(i32::MAX);
                break;
            }
        }
        width = (value as i32) - 1;
    }
    Some((motion, width))
}

/// Return true if `line` begins with a Vimscript line-continuation (`\` or `"\\ `) after leading ASCII blanks.
fn is_continuation_line(line: &[u8]) -> bool {
    let trimmed = line
        .iter()
        .position(|&b| b != b' ' && b != b'\t')
        .map_or(&[][..], |idx| &line[idx..]);
    trimmed.starts_with(b"\\") || trimmed.starts_with(b"\"\\ ")
}

/// Strip leading ASCII blanks and a single `\` continuation marker, returning the remainder.
fn strip_continuation_prefix(line: &[u8]) -> Option<&[u8]> {
    let trimmed = line
        .iter()
        .position(|&b| b != b' ' && b != b'\t')
        .map_or(&[][..], |idx| &line[idx..]);
    trimmed.strip_prefix(b"\\")
}

/// Encode `restart_edit` state into key bytes for typeahead re-entry.
fn reedit_typebuf_bytes(restart: i32) -> Vec<u8> {
    match restart {
        86 => b"gR".to_vec(),
        73 => b"i".to_vec(),
        _ => vec![restart as u8],
    }
}

pub fn reovim_valid_yank_reg(register: i32, writing: bool) -> bool {
    is_valid_yank_register(register, writing)
}

pub fn reovim_get_default_register_name() -> i32 {
    let mut name = 0;
    super::clipboard::clipboard_adjust(&mut name, true, false);
    name
}

/// The first of the editor's own registers from `index` on that holds text.
pub(super) fn next_filled(index: usize) -> Option<Slot> {
    (index..Slot::OWN)
        .filter_map(Slot::at)
        .find(|&slot| !registers::shape(slot).empty)
}

pub(super) fn filled_count() -> usize {
    (0..Slot::OWN)
        .filter_map(Slot::at)
        .filter(|&slot| !registers::shape(slot).empty)
        .count()
}

/// Replaces the register `name`, which `""` reads from now on when `unnamed`. False when there is
/// no such register.
pub fn op_reg_set(name: i8, value: YankRegister, unnamed: bool) -> bool {
    let Some(slot) = Slot::of_name(i32::from(name)) else {
        return false;
    };
    registers::set(slot, value);
    if unnamed {
        registers::set_previous(Some(slot));
    }
    true
}

pub(super) fn set_previous_by_name(name: i8) -> bool {
    let slot = Slot::of_name(i32::from(name));
    if slot.is_some() {
        registers::set_previous(slot);
        reovim_base::clipboard_screens::unnamed_written();
    }
    slot.is_some()
}

/// Makes a block as wide as its widest line.
pub(crate) fn widen_block(register: &mut YankRegister) {
    if register.motion == 2 {
        let width = register
            .lines()
            .iter()
            .map(|line| reovim_base::cells::string_cells_within(line.as_bytes()))
            .max()
            .unwrap_or(0);
        register.width = register.width.max(width as i32 - 1);
    }
}

/// The register to use for `name`: to put it (`mode` 0), to yank into it (1, `""` reads it
/// afterwards), or to put it when `"*` and `"+` are empty without a clipboard (2). Asks the
/// clipboard provider for its text.
pub fn yank_register(name: i32, mode: i32) -> Slot {
    let provided = if mode == 1 {
        None
    } else {
        provided_register(name)
    };
    provided.unwrap_or_else(|| stored_register(name, mode))
}

/// The register `name` with the text that the clipboard provider gives for it now. `None` when it
/// is not asked for this name or gave nothing usable; [`stored_register`] says what to use then.
pub(crate) fn provided_register(name: i32) -> Option<Slot> {
    super::clipboard::clipboard_get(name, false).and_then(|(slot, valid)| valid.then_some(slot))
}

/// [`yank_register`] without the clipboard provider.
pub(crate) fn stored_register(name: i32, mode: i32) -> Slot {
    if mode != 1 {
        if mode == 2 && matches!(name, 42 | 43) {
            return Slot::NOTHING;
        }
        if matches!(name, 0 | 34 | 42 | 43)
            && let Some(previous) = registers::previous()
        {
            return previous;
        }
    }
    let slot = Slot::of_name(name).unwrap_or(Slot::YANKED);
    if mode == 1 {
        registers::set_previous(Some(slot));
    }
    slot
}

/// The register `name` and whether it holds lines; `None` when it cannot be put.
pub fn yank_register_mline(name: i32) -> Option<(Rc<YankRegister>, bool)> {
    if (name != 0 && !is_valid_yank_register(name, false)) || name == 95 {
        return None;
    }
    let register = registers::get(yank_register(name, 0));
    let linewise = register.motion == 1;
    Some((register, linewise))
}

pub fn reovim_shift_delete_registers(append: bool) {
    registers::shift_deleted();
    if !append {
        registers::set_previous(Some(Slot::DELETED));
    }
}

pub(crate) fn clear_registers() {
    (0..Slot::COUNT)
        .filter_map(Slot::at)
        .for_each(registers::clear);
}

/// A register of the type `regtype`, still without lines.
pub(super) fn prepare_register(regtype: &[u8]) -> Option<YankRegister> {
    let mut register = YankRegister::EMPTY;
    (register.motion, register.width) = parse_yankreg_type(regtype)?;
    Some(register)
}

/// Settles the type of a register whose lines are complete.
pub(super) fn finish_register(register: &mut YankRegister, clipboard_adjust: bool) {
    let count = register.lines().len();
    let last_empty = register
        .lines()
        .last()
        .is_some_and(|line| line.as_bytes().is_empty());
    let (motion, kept) = finish_yankreg_plan(register.motion, count, last_empty, clipboard_adjust);
    register.motion = motion;
    if kept < count {
        register.pop_line();
    }
    widen_block(register);
}

/// Puts `lines` as the register type `regtype` says (`nvim_put`).
pub fn put_as(regtype: (i32, i32), lines: &[&[u8]], direction: i32, flags: i32) {
    let last_empty = lines.last().is_some_and(|line| line.is_empty());
    let (motion, kept) = finish_yankreg_plan(regtype.0, lines.len(), last_empty, false);
    let lines = &lines[..kept];
    let width = if motion == 2 {
        let widest = lines.iter().map(|line| host::cells(line)).max();
        regtype.1.max(widest.unwrap_or(0) as i32 - 1)
    } else {
        regtype.1
    };
    put::put_texts(lines, motion, width, direction, flags);
}

/// Stores recorded keys. An upper case `name` adds them to the last line.
fn stuff_yank(name: i32, text: &[u8]) -> bool {
    if name != 0 && !is_valid_yank_register(name, true) {
        return false;
    }
    if name == 95 {
        return true;
    }
    let slot = yank_register(name, 1);
    let time = crate::os_time::entry_os_time();
    let old = registers::shape(slot);
    if matches!(name, 65..=90) && old.lines > 0 {
        registers::change(slot, |register| {
            if let Some(last) = register.lines_mut().last_mut() {
                last.push(text);
            }
            register.timestamp = time;
        });
    } else {
        let lines = [RegisterLine::new(text)];
        registers::set(slot, YankRegister::new(0, old.width, time, lines));
    }
    true
}

/// The register to write `name` to, emptied unless text is added, and what `""` read before.
fn init_write(name: i32, append: bool) -> Option<(Slot, Option<Slot>)> {
    if !is_valid_yank_register(name, true) {
        host::invalid_register(name);
        return None;
    }
    let previous = registers::previous();
    let slot = yank_register(name, 1);
    if !matches!(name, 65..=90) && !append {
        registers::clear(slot);
    }
    Some((slot, previous))
}

fn finish_write(name: i32, slot: Slot, previous: Option<Slot>) {
    super::clipboard::clipboard_set(name, slot);
    if name == 34 || previous == Some(slot) {
        reovim_base::clipboard_screens::unnamed_written();
    }
    if name != 34 {
        registers::set_previous(previous);
    }
}

/// The lines of a text as a register keeps them.
struct TextLines<'a> {
    text: &'a [u8],
    start: usize,
    left: usize,
    /// The width of the widest line so far, when the register will be a block.
    widest: Option<usize>,
}

impl<'a> TextLines<'a> {
    /// `motion` is the type of the register, not -1.
    fn new(text: &'a [u8], motion: i32) -> Self {
        let extra_line = motion == 0 || text.last() != Some(&b'\n');
        Self {
            text,
            start: 0,
            left: memchr::memchr_iter(b'\n', text).count() + usize::from(extra_line),
            widest: (motion == 2).then_some(0),
        }
    }
}

impl<'a> Iterator for TextLines<'a> {
    type Item = Cow<'a, [u8]>;

    fn next(&mut self) -> Option<Self::Item> {
        self.left = self.left.checked_sub(1)?;
        let rest = &self.text[self.start.min(self.text.len())..];
        let line = &rest[..memchr::memchr(b'\n', rest).unwrap_or(rest.len())];
        let missing = if line.len() == rest.len() {
            missing_bytes(line)
        } else {
            0
        };
        if let Some(widest) = &mut self.widest {
            let mut width = 0i32;
            let mut at = 0;
            while at < line.len() {
                width = width.wrapping_add(host::character_cells(&rest[at..]));
                at += crate::utf8::byte_length_slice(&rest[at..]);
            }
            *widest = (*widest).max(width as usize);
        }
        self.start += line.len() + 1;
        Some(build_str_to_reg_line(line, missing))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.left, Some(self.left))
    }
}

impl ExactSizeIterator for TextLines<'_> {}

/// Adds the lines of `text` to the register (`str_to_reg`); the first one goes on in the last line
/// of characters that are there.
fn add_text(slot: Slot, text: &[u8], motion: i32, block_width: i32) {
    let motion = resolve_str_to_reg_motion(motion, false, text);
    let time = crate::os_time::entry_os_time();
    let mut lines = TextLines::new(text, motion);
    registers::change(slot, |register| {
        if register.motion == 0
            && let Some(last) = register.lines_mut().last_mut()
            && let Some(first) = lines.next()
        {
            last.push(&first);
        }
        if lines.left != 0 {
            register.append_lines(lines.by_ref().map(|line| RegisterLine::new(&line)));
        }
        settle_written(register, motion, block_width, lines.widest, time);
    });
}

/// Adds the lines `strings` to the register.
fn add_lines(slot: Slot, strings: &[&[u8]], motion: i32, block_width: i32) {
    let motion = resolve_str_to_reg_motion(motion, true, &[]);
    let time = crate::os_time::entry_os_time();
    let widest = (motion == 2).then(|| {
        let widths = strings.iter().map(|text| host::cells(text));
        widths.max().unwrap_or(0)
    });
    registers::change(slot, |register| {
        if register.lines().is_empty() && strings.is_empty() {
            register.clear();
            return;
        }
        register.append_lines(strings.iter().map(|text| RegisterLine::new(text)));
        settle_written(register, motion, block_width, widest, time);
    });
}

/// Sets what a write changes next to the lines. `widest` is there for a block.
fn settle_written(
    register: &mut YankRegister,
    motion: i32,
    block_width: i32,
    widest: Option<usize>,
    time: u64,
) {
    register.motion = motion;
    register.width = match widest {
        Some(widest) if block_width == -1 => widest as i32 - 1,
        Some(_) => block_width,
        None => 0,
    };
    register.timestamp = time;
    register.set_extra(None);
}

/// Writes `text` to the register `name` (`write_reg_contents_ex`).
pub(super) fn write_register(name: i32, text: &[u8], append: bool, motion: i32, width: i32) {
    match name {
        47 => host::set_search_pattern(text),
        35 => {
            let number = if text.first().is_some_and(u8::is_ascii_digit) {
                let number = reovim_base::text::atoi(text);
                if host::buffer_number(number).is_null() {
                    host::missing_buffer(number);
                    return;
                }
                number
            } else {
                host::buffer_by_pattern(text)
            };
            if !host::buffer_number(number).is_null() {
                reovim_base::window_cursor::current_mut().write(win::ALT_FNUM, number);
            }
        }
        61 => REG_STATE.with(|s| s.expr_line.borrow_mut().write(text, append)),
        95 => {}
        _ => {
            let Some((slot, previous)) = init_write(name, append) else {
                return;
            };
            add_text(slot, text, motion, width);
            finish_write(name, slot, previous);
        }
    }
}

/// Writes the lines `strings` to the register `name` (`write_reg_contents_lst`).
pub(super) fn write_register_lines(
    name: i32,
    strings: &[&[u8]],
    append: bool,
    motion: i32,
    width: i32,
) {
    match (name, strings) {
        (47 | 61, []) => write_register(name, b"", append, motion, width),
        (47 | 61, [text]) => write_register(name, text, append, motion, width),
        (47 | 61, _) => {
            crate::message::emsg_cstr(
                c"E883: Search pattern and expression register may not contain two or more lines",
            );
        }
        (95, _) => {}
        _ => {
            if let Some((slot, previous)) = init_write(name, append) {
                add_lines(slot, strings, motion, width);
                finish_write(name, slot, previous);
            }
        }
    }
}

/// The type of the register `name`, and its width when it is a block; `None` when it holds nothing.
pub(super) fn register_type(name: i32) -> Option<(i32, Option<i32>)> {
    if is_charwise_special_reg(name) {
        return Some((0, None));
    }
    if name != 0 && !is_valid_yank_register(name, false) {
        return None;
    }
    let register = registers::get(yank_register(name, 0));
    register.is_set().then(|| {
        let width = (register.motion == 2).then_some(register.width);
        (register.motion, width)
    })
}

/// A text for the caller of `get_reg_contents`: itself, or a list with it.
fn wrap_one_line(
    text: Option<RegisterLine>,
    as_list: bool,
) -> reovim_state::upcalls_l5_input::RegisterContents {
    let text = text.and_then(|line| line.to_text());
    if !as_list {
        return reovim_state::upcalls_l5_input::RegisterContents::Text(text);
    }
    let list = crate::value::shared::OwnedList::with_capacity(1);
    list.append_owned_text(text);
    reovim_state::upcalls_l5_input::RegisterContents::List(Some(list))
}

/// The lines of the register `name` and its type, for `getreginfo()`: both of the same answer when
/// a clipboard provider gives them. `None` when there is no text.
pub(crate) fn register_info(name: i32) -> Option<(crate::value::shared::OwnedList, i32, i32)> {
    use reovim_state::upcalls_l5_input::RegisterContents;
    if is_charwise_special_reg(name) {
        // The expression of "=, not its value.
        let RegisterContents::List(list) = register_contents(name, 2 | 4) else {
            return None;
        };
        return list.map(|list| (list, 0, 0));
    }
    if name != 0 && !is_valid_yank_register(name, false) {
        return None;
    }
    let register = registers::get(yank_register(name, 2));
    register.is_set().then(|| {
        (
            controller::list_of_lines(&register),
            register.motion,
            register.width,
        )
    })
}

/// What the register `name` holds, as a string or (`flags` 4) a list that the caller owns.
/// `flags` 1 leaves `"=` out and 2 gives its expression instead of the value.
pub(super) fn register_contents(
    name: i32,
    flags: i32,
) -> reovim_state::upcalls_l5_input::RegisterContents {
    use reovim_state::upcalls_l5_input::RegisterContents;
    let as_list = flags & 4 != 0;
    let empty = || {
        if as_list {
            RegisterContents::List(None)
        } else {
            RegisterContents::Text(None)
        }
    };
    if name == 61 {
        if flags & 1 != 0 {
            return empty();
        }
        let text = if flags & 2 != 0 {
            expression_source()
        } else {
            expression_result()
        };
        return wrap_one_line(text, as_list);
    }
    let name = if name == 64 { 34 } else { name };
    if name != 0 && !is_valid_yank_register(name, false) {
        return empty();
    }
    match special_register(name, false) {
        SpecialRegister::Missing => return empty(),
        SpecialRegister::Text(text) => return wrap_one_line(Some(text), as_list),
        SpecialRegister::NotSpecial => {}
    }
    let register = registers::get(yank_register(name, 2));
    if !register.is_set() {
        return empty();
    }
    if as_list {
        return RegisterContents::List(Some(controller::list_of_lines(&register)));
    }
    let linewise = register.motion == 1;
    let lines = register.lines();
    let text = match lines {
        [line] if !linewise => HeapText::copy_of(line.as_bytes()),
        _ => joined_register_lines(lines.iter().map(RegisterLine::as_bytes), linewise),
    };
    RegisterContents::Text(Some(text))
}

pub(super) fn register_contents_raw(name: i32, flags: i32) -> *mut c_void {
    match register_contents(name, flags) {
        reovim_state::upcalls_l5_input::RegisterContents::Text(text) => {
            reovim_base::c_memory::text_or_null(text.as_ref().map(|text| text.to_bytes())).cast()
        }
        reovim_state::upcalls_l5_input::RegisterContents::List(list) => list
            .map_or(ptr::null_mut(), |list| {
                list.into_address().cast_mut().cast()
            }),
    }
}

fn put_reedit_in_typebuf(silent: bool) {
    let restart = reovim_base::editor_globals::restart_edit();
    if restart != 0
        && super::buffer::insert_typeahead(&reedit_typebuf_bytes(restart), -1, 0, true, silent)
    {
        reovim_base::editor_globals::set_restart_edit(0);
    }
}

/// `text` up to its first NUL, with the bytes escaped that would start a special key.
fn escaped_keys(text: &[u8]) -> Vec<u8> {
    let text = &text[..memchr::memchr(0, text).unwrap_or(text.len())];
    let mut keys = vec![0; text.len() * 4 + 1];
    let length = crate::text_unicode::escape_keys_into(text, &mut keys, 128, 254, 88);
    keys.truncate(length);
    keys
}

/// Puts `text` in front of the typeahead; with `escape` it is typed text and mapped.
fn put_in_typebuf(text: &[u8], escape: bool, colon: bool, silent: bool) -> bool {
    let insert = |text: &[u8], remap| super::buffer::insert_typeahead(text, remap, 0, true, silent);
    put_reedit_in_typebuf(silent);
    (!colon || insert(b"\n", -1))
        && if escape {
            insert(&escaped_keys(text), -1)
        } else {
            insert(text, 0)
        }
        && (!colon || insert(b":", -1))
}

/// Joins the continuation lines that end at `end` to the line they continue, and says where that
/// one is.
fn execreg_line_continuation(lines: &[RegisterLine], end: usize) -> (usize, Vec<u8>) {
    let start = (1..end)
        .rev()
        .find(|&index| !is_continuation_line(lines[index].as_bytes()))
        .unwrap_or(0);
    let mut joined = lines[start].as_bytes().to_vec();
    for line in &lines[start + 1..=end] {
        joined.extend_from_slice(strip_continuation_prefix(line.as_bytes()).unwrap_or(&[]));
    }
    (start, joined)
}

/// Puts the register `name` in front of the typeahead, to be executed.
pub(super) fn do_execreg(name: i32, colon: bool, add_newline: bool, silent: bool) -> bool {
    let name = if name == 64 {
        let last = REG_STATE.with(|s| s.last_executed.get());
        if last == 0 {
            host::execution_error(0);
            return false;
        }
        last
    } else {
        name
    };
    if matches!(name, 37 | 35) || !is_valid_yank_register(name, false) {
        host::invalid_register(name);
        return false;
    }
    REG_STATE.with(|s| s.last_executed.set(name));
    match name {
        95 => return true,
        58 => {
            let Some(last) = reovim_base::editor_globals::LAST_CMDLINE.get() else {
                host::execution_error(1);
                return false;
            };
            reovim_base::editor_globals::NEW_LAST_CMDLINE.take();
            let controls: [u8; 31] = array::from_fn(|index| index as u8 + 1);
            let arabic = reovim_base::live_state::arabic_shaping();
            let escaped = crate::text_unicode::escape_chars(last.to_bytes(), &controls, 22, arabic);
            // Visual mode puts "'<,'>" there again.
            let text = if reovim_base::editor_globals::visual_active() {
                escaped.strip_prefix(b"'<,'>").unwrap_or(&escaped)
            } else {
                &escaped
            };
            return put_in_typebuf(text, true, true, silent);
        }
        61 => {
            return expression_result().is_some_and(|text| {
                put_in_typebuf(text.as_c_str().to_bytes(), true, colon, silent)
            });
        }
        46 => {
            let Some(text) = super::edit::last_insert_text() else {
                host::execution_error(2);
                return false;
            };
            return put_in_typebuf(text.as_c_str().to_bytes(), false, colon, silent);
        }
        _ => {}
    }
    let register = registers::get(yank_register(name, 0));
    if !register.is_set() {
        return false;
    }
    let remap = if colon { -1 } else { 0 };
    let insert = |text: &[u8]| super::buffer::insert_typeahead(text, remap, 0, true, silent);
    put_reedit_in_typebuf(silent);
    let lines = register.lines();
    let mut index = lines.len();
    while index != 0 {
        index -= 1;
        if (register.motion == 1 || index + 1 < lines.len() || add_newline) && !insert(b"\n") {
            return false;
        }
        let text = lines[index].as_bytes();
        let keys = if colon && index > 0 && is_continuation_line(text) {
            let (start, joined) = execreg_line_continuation(lines, index);
            index = start;
            escaped_keys(&joined)
        } else {
            escaped_keys(text)
        };
        if !insert(&keys) || (colon && !insert(b":")) {
            return false;
        }
    }
    reovim_base::editor_globals::set_reg_executing(if name == 0 { 34 } else { name });
    reovim_base::editor_globals::set_pending_end_reg_executing(0);
    true
}

/// Starts recording into the register `character`, or ends the recording that runs.
pub(super) fn do_record(character: i32) -> bool {
    if reovim_base::editor_globals::reg_recording() == 0 {
        if !matches!(character, 48..=57 | 65..=90 | 97..=122 | 34) {
            return false;
        }
        reovim_base::editor_globals::set_reg_recording(character);
        host::show_mode();
        REG_STATE.with(|s| s.recording_name.set(character));
        host::recording_event(true);
        return true;
    }
    let mut text = super::buffer::take_recorded();
    let length = crate::text_unicode::unescape_keys_bytes(&mut text, 128, 254, 88);
    text.truncate(length);
    let name = REG_STATE.with(|s| s.recording_name.get());
    {
        let event = EventScope::enter();
        event.add_bytes(b"regcontents", &text);
        event.add_bytes(b"regname", &[name as u8]);
        event.set_keys_readonly();
        host::recording_event(false);
    }
    reovim_base::editor_globals::set_reg_recorded(reovim_base::editor_globals::reg_recording());
    reovim_base::editor_globals::set_reg_recording(0);
    if reovim_base::option_values::CMDHEIGHT.get() == 0 || host::ui_messages() {
        host::show_mode();
    } else {
        crate::message::msg_cstr(c"", 0);
    }
    let previous = registers::previous();
    let stored = stuff_yank(REG_STATE.with(|s| s.recording_name.get()), &text);
    registers::set_previous(previous);
    stored
}

/// What a register that is not in the table gives.
pub(crate) enum SpecialRegister {
    Text(RegisterLine),
    /// It is one of them, but has no text now.
    Missing,
    NotSpecial,
}

/// The text of `"%`, `"#`, `"=`, `":`, `"/`, `".` and `"_`, and with `errors` (which also says why
/// there is none) of the file name, word and line under the cursor.
pub(crate) fn special_register(name: i32, errors: bool) -> SpecialRegister {
    let missing = |error| {
        if errors {
            host::execution_error(error);
        }
        None
    };
    let text = match name {
        37 => {
            if errors {
                host::check_filename();
            }
            crate::value::window::host::curbuf_live()
                .and_then(|buffer| buffer.read_cstr(buf::FNAME))
                .map(|name| RegisterLine::new(name.to_bytes()))
        }
        35 => host::alternate_filename(errors),
        61 => expression_result(),
        58 => match reovim_base::editor_globals::LAST_CMDLINE.get() {
            Some(last) => Some(RegisterLine::new(last.to_bytes())),
            None => missing(1),
        },
        47 => match crate::search::patterns::state::last_used_pattern() {
            Some(pattern) => Some(RegisterLine::new(pattern.as_cstr().to_bytes())),
            None => missing(3),
        },
        46 => super::edit::last_insert_text().or_else(|| missing(2)),
        6 | 16 if errors => host::file_name_at_cursor(name == 16),
        23 | 1 if errors => host::cursor_identifier(if name == 23 { 1 | 2 } else { 2 }),
        12 if errors => Some(host::cursor_line()),
        95 => Some(RegisterLine::new(b"")),
        _ => return SpecialRegister::NotSpecial,
    };
    text.map_or(SpecialRegister::Missing, SpecialRegister::Text)
}

/// Whether the text of `name` goes in as it is, also when the caller did not ask for that.
fn is_always_literal(name: i32) -> bool {
    matches!(name, 42 | 43 | 48..=57 | 65..=90 | 97..=122)
}

pub(super) fn cmdline_paste_reg(name: i32, literal: bool, remove_newline: bool) -> bool {
    let literal = literal || is_always_literal(name);
    let register = registers::get(yank_register(name, 0));
    if !register.is_set() {
        return false;
    }
    let count = register.lines().len();
    for (index, line) in register.lines().iter().enumerate() {
        host::paste_in_cmdline(line.as_c_str(), literal);
        if index + 1 < count && !remove_newline {
            host::paste_in_cmdline(c"\r", literal);
        }
        super::os::reovim_os_breakcheck();
        if reovim_base::editor_globals::got_int() {
            return false;
        }
    }
    true
}

/// Inserts the register `name`, or `register`, as if it was typed. False when that fails.
pub fn insert_reg(name: i32, register: Option<&YankRegister>, literal: bool) -> bool {
    let literal = literal || is_always_literal(name);
    super::os::reovim_os_breakcheck();
    if reovim_base::editor_globals::got_int() || (name != 0 && !is_valid_yank_register(name, false))
    {
        return false;
    }
    if name == 46 {
        return super::edit::text::reovim_stuff_inserted(0, 1, true);
    }
    match special_register(name, true) {
        SpecialRegister::Missing => return false,
        SpecialRegister::Text(text) => {
            super::buffer::stuff_escaped(text.as_c_str().to_bytes(), literal);
            return true;
        }
        SpecialRegister::NotSpecial => {}
    }
    let held;
    let register = match register {
        Some(register) => register,
        None => {
            held = registers::get(yank_register(name, 0));
            &held
        }
    };
    if !register.is_set() {
        return false;
    }
    let count = register.lines().len();
    for (index, line) in register.lines().iter().enumerate() {
        if name == 45 && register.motion == 0 {
            let mut direction = -1;
            if reovim_base::live_state::mode_state() & 0x100 != 0 {
                if host::save_cursor() == 0 {
                    return false;
                }
                let replaced = host::character_count(register.lines()[0].as_c_str());
                host::delete_characters(replaced, true);
                let position = reovim_base::window_cursor::cursor();
                if !super::edit::motion::reovim_oneright() {
                    direction = 1;
                }
                reovim_base::window_cursor::set_cursor(position);
            }
            super::buffer::reovim_append_char_to_redobuff(18);
            super::buffer::reovim_append_char_to_redobuff(name);
            put::do_put(name, None, direction, 1, 2);
        } else {
            super::buffer::stuff_escaped(line.as_c_str().to_bytes(), literal);
            if register.motion == 1 || index + 1 < count {
                super::buffer::reovim_stuff_char(10);
            }
        }
    }
    true
}

/// One line of a yanked block, with the parts of characters at its edges as spaces.
fn yanked_line(
    text: &[u8],
    start_spaces: usize,
    end_spaces: usize,
    exclude_spaces: bool,
) -> RegisterLine {
    let (text, end_spaces) = if exclude_spaces {
        let kept = text.iter().rposition(|byte| !matches!(byte, b' ' | b'\t'));
        (&text[..kept.map_or(0, |last| last + 1)], 0)
    } else {
        (text, end_spaces)
    };
    if start_spaces + end_spaces == 0 {
        return RegisterLine::new(text);
    }
    let spaces = vec![b' '; start_spaces.max(end_spaces)];
    let mut line = RegisterLine::EMPTY;
    line.push_parts(&[&spaces[..start_spaces], text, &spaces[..end_spaces]]);
    line
}

/// Gives the text that the operator put into `slot` to the clipboard, if its register stands for
/// that, and to the `TextYankPost` autocommands.
pub(crate) fn tell_yanked(operator: &OperatorArguments, slot: Slot) {
    super::clipboard::clipboard_set(operator.register, slot);
    if controller::has_event() {
        controller::do_autocmd_textyankpost(operator, &registers::get(slot));
    }
}

/// Yanks the text of the operator into its register. False, with a beep, for a register that
/// cannot be written.
pub fn op_yank(operator: &mut OperatorArguments, message: bool) -> bool {
    let name = operator.register;
    if name != 0 && !is_valid_yank_register(name, true) {
        super::reader::reovim_beep_flush();
        return false;
    }
    if name == 95 {
        return true;
    }
    let slot = yank_register(name, 1);
    controller::op_yank_reg(operator, message, slot, matches!(name, 65..=90));
    reovim_base::clipboard_screens::unnamed_written();
    if name == 0 {
        super::clipboard::yanked(slot);
    }
    tell_yanked(operator, slot);
    true
}

pub(crate) use reovim_get_default_register_name as get_default_register_name;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_split_at_its_line_breaks() {
        let split = |text: &'static [u8], motion| {
            let lines = TextLines::new(text, motion);
            let count = lines.len();
            let lines: Vec<_> = lines.map(Cow::into_owned).collect();
            assert_eq!(lines.len(), count);
            lines
        };
        assert_eq!(split(b"a\nb", 0), [&b"a"[..], b"b"]);
        assert_eq!(split(b"a\nb\n", 1), [&b"a"[..], b"b"]);
        assert_eq!(split(b"a\n", 0), [&b"a"[..], b""]);
        assert_eq!(split(b"", 1), [b""]);
        assert_eq!(split(b"a\0\nb", 1), [&b"a\n"[..], b"b"]);
        assert_eq!(split(b"\xf0\x9f", 0), [b"\xf0\x9f\n\n"]);
    }

    #[test]
    fn continuation_lines_are_joined_to_the_line_before_them() {
        let lines: Vec<_> = [
            &b"echo 1"[..],
            b"let x = [",
            b"  \\ 1,",
            b"\"\\ note",
            b"  \\ 2]",
        ]
        .iter()
        .map(|text| RegisterLine::new(text))
        .collect();
        assert_eq!(
            execreg_line_continuation(&lines, 4),
            (1, b"let x = [ 1, 2]".to_vec())
        );
        assert_eq!(
            execreg_line_continuation(&lines[2..], 2),
            (0, b"  \\ 1, 2]".to_vec())
        );
    }

    #[test]
    fn valid_yank_register_read_vs_write() {
        for &c in b"09azAZ#\"-_*+" {
            assert!(is_valid_yank_register(i32::from(c), true));
            assert!(is_valid_yank_register(i32::from(c), false));
        }
        for &c in b"/.%:=" {
            assert!(!is_valid_yank_register(i32::from(c), true));
            assert!(is_valid_yank_register(i32::from(c), false));
        }
        assert!(!is_valid_yank_register(0, false));
        assert!(!is_valid_yank_register(i32::from(b'!'), false));
    }

    #[test]
    fn parse_yankreg_type_variants_and_errors() {
        assert_eq!(parse_yankreg_type(b""), Some((-1, 0)));
        assert_eq!(parse_yankreg_type(b"\0"), Some((-1, 0)));
        assert_eq!(parse_yankreg_type(b"v"), Some((0, 0)));
        assert_eq!(parse_yankreg_type(b"c"), Some((0, 0)));
        assert_eq!(parse_yankreg_type(b"V"), Some((1, 0)));
        assert_eq!(parse_yankreg_type(b"l"), Some((1, 0)));
        assert_eq!(parse_yankreg_type(b"b"), Some((2, 0)));
        assert_eq!(parse_yankreg_type(&[22]), Some((2, 0)));
        assert_eq!(parse_yankreg_type(b"b10"), Some((2, 9)));
        assert_eq!(parse_yankreg_type(&[22, b'1']), Some((2, 0)));
        assert_eq!(parse_yankreg_type(b"b0"), Some((2, -1)));
        assert_eq!(
            parse_yankreg_type(b"b999999999999"),
            Some((2, i32::MAX - 1))
        );
        assert_eq!(parse_yankreg_type(b"v10"), None);
        assert_eq!(parse_yankreg_type(b"b10x"), None);
        assert_eq!(parse_yankreg_type(b"bx"), None);
        assert_eq!(parse_yankreg_type(b"x"), None);
    }

    #[test]
    fn continuation_line_detection_and_strip() {
        assert!(is_continuation_line(b"\\ foo"));
        assert!(is_continuation_line(b" \t\\bar"));
        assert!(is_continuation_line(b"  \"\\ comment"));
        assert!(!is_continuation_line(b"  \"\\nospace"));
        assert!(!is_continuation_line(b"echo 1"));
        assert!(!is_continuation_line(b"   "));

        assert_eq!(strip_continuation_prefix(b"  \t\\rest"), Some(&b"rest"[..]));
        assert_eq!(strip_continuation_prefix(b"\\"), Some(&b""[..]));
        assert_eq!(strip_continuation_prefix(b"  \"\\ comment"), None);
        assert_eq!(strip_continuation_prefix(b"plain"), None);
    }

    #[test]
    fn reedit_typebuf_bytes_encodings() {
        assert_eq!(reedit_typebuf_bytes(86), b"gR");
        assert_eq!(reedit_typebuf_bytes(73), b"i");
        assert_eq!(reedit_typebuf_bytes(i32::from(b'a')), b"a");
    }

    #[test]
    fn motion_resolution() {
        assert_eq!(resolve_str_to_reg_motion(2, false, b"hi\n"), 2);
        assert_eq!(resolve_str_to_reg_motion(-1, true, b"hi"), 1);
        assert_eq!(resolve_str_to_reg_motion(-1, false, b"hi\n"), 1);
        assert_eq!(resolve_str_to_reg_motion(-1, false, b"hi\r"), 1);
        assert_eq!(resolve_str_to_reg_motion(-1, false, b"hi"), 0);
        assert_eq!(resolve_str_to_reg_motion(-1, false, b""), 0);
    }

    #[test]
    fn finish_yankreg_plan_and_special_reg_classification() {
        assert_eq!(finish_yankreg_plan(-1, 3, true, false), (1, 2));
        assert_eq!(finish_yankreg_plan(-1, 3, false, false), (0, 3));
        assert_eq!(finish_yankreg_plan(1, 3, true, true), (1, 2));
        assert_eq!(finish_yankreg_plan(1, 3, true, false), (1, 3));
        assert_eq!(finish_yankreg_plan(0, 1, true, true), (0, 1));

        assert!(is_charwise_special_reg(i32::from(b'%')));
        assert!(is_charwise_special_reg(i32::from(b'_')));
        assert!(!is_charwise_special_reg(i32::from(b'a')));
    }

    #[test]
    fn a_yanked_line_gets_its_spaces_or_loses_its_blanks() {
        assert_eq!(yanked_line(b"ab \t", 2, 3, false).as_bytes(), b"  ab \t   ");
        assert_eq!(yanked_line(b"ab \t", 2, 3, true).as_bytes(), b"  ab");
        assert_eq!(yanked_line(b"ab", 0, 0, false).as_bytes(), b"ab");
        assert_eq!(yanked_line(b"", 0, 1, false).as_bytes(), b" ");
    }

    #[test]
    fn expr_depth_and_yank_post_guards_enforce_limits_and_drop_cleanly() {
        let mut guards = Vec::new();
        for _ in 0..MAX_EXPR_EVAL_DEPTH {
            guards.push(ExprDepthGuard::try_enter().expect("within depth limit"));
        }
        assert!(ExprDepthGuard::try_enter().is_none());
        guards.pop();
        assert!(ExprDepthGuard::try_enter().is_some());
        drop(guards);

        let yp = YankPostGuard::try_enter().expect("first yank post succeeds");
        assert!(YankPostGuard::try_enter().is_none());
        drop(yp);
        assert!(YankPostGuard::try_enter().is_some());
    }

    #[test]
    fn expr_line_buffer_sets_appends_and_clears_with_nul() {
        let mut buf = ExprLineBuffer::new();
        assert_eq!(buf.as_bytes(), None);
        assert!(buf.as_cstr().is_none());

        buf.write(b"1 + ", false);
        assert_eq!(buf.as_bytes(), Some(&b"1 + "[..]));
        assert!(buf.as_cstr().is_some());

        buf.write(b"2", true);
        assert_eq!(buf.as_bytes(), Some(&b"1 + 2"[..]));

        buf.write(b"42", false);
        assert_eq!(buf.as_bytes(), Some(&b"42"[..]));

        buf.set(None);
        assert_eq!(buf.as_bytes(), None);
        assert!(buf.as_cstr().is_none());
    }

    #[test]
    fn register_lines_are_built_and_joined() {
        assert_eq!(&*build_str_to_reg_line(b"a\0b\0", 0), b"a\nb\n");
        assert_eq!(&*build_str_to_reg_line(b"a\xf0\x9f", 2), b"a\xf0\x9f\n\n");
        let cut_off: [(&[u8], usize); 7] = [
            (b"", 0),
            (b"abc", 0),
            (b"\xc3\xa9", 0),
            (b"abc\xc3", 1),
            (b"\xf0\x9f", 2),
            (b"\xc3\xa9\x95", 0),
            (b"\x95\x95\x95\x95\x95\x95", 0),
        ];
        for (line, missing) in cut_off {
            assert_eq!(missing_bytes(line), missing, "{line:?}");
        }

        let lines: [&[u8]; 3] = [b"one", b"two", b"three"];
        let charwise = joined_register_lines(lines.into_iter(), false);
        assert_eq!(charwise.to_bytes(), b"one\ntwo\nthree");

        let linewise = joined_register_lines(lines.into_iter(), true);
        assert_eq!(linewise.to_bytes(), b"one\ntwo\nthree\n");

        for length in [0, 126, 127, 128, 129, 5000] {
            for count in [1, 2, 9] {
                let line = vec![b'x'; length];
                let mut text = [&line[..], b"\n"].concat().repeat(count);
                let lines = std::iter::repeat_n(&line[..], count);
                assert_eq!(joined_register_lines(lines.clone(), true).to_bytes(), text);
                text.pop();
                assert_eq!(joined_register_lines(lines, false).to_bytes(), text);
            }
        }
    }
}
