//! Register storage remains native-owned; selection, copying and metadata run in Rust.
pub mod controller;
pub mod put;
pub mod retired;
use crate::decoration::ApiString;
pub use crate::value::abi_types::{BlockDefinition, YankRegister};
use crate::value::operators::XmallocLineBuf;
use core::{
    cell::{Cell, RefCell},
    ffi::{CStr, c_void},
    ptr,
};

/// Pure Safe Rust helper shifting numbered delete registers `"1..="8` down to `"2..="9`.
fn shift_delete_register_slots(regs: &mut [YankRegister]) {
    if regs.len() >= 10 {
        regs[1..10].rotate_right(1);
    }
}

/// Pure Safe Rust builder appending `suffix` onto `existing` for uppercase `reovim_stuff_yank`.
fn build_appended_reg_line(existing: &[u8], suffix: &[u8]) -> XmallocLineBuf {
    let mut out = XmallocLineBuf::with_capacity(existing.len() + suffix.len());
    out.push_slice(existing);
    out.push_slice(suffix);
    out
}

/// Pure Safe Rust builder for `reovim_str_to_reg` lines: concatenates `prefix` + `segment`
/// and translates embedded NUL bytes to `\n` (0x0A) per Neovim register encoding.
fn build_str_to_reg_line(prefix: &[u8], segment: &[u8]) -> XmallocLineBuf {
    let mut bytes = Vec::with_capacity(prefix.len() + segment.len());
    bytes.extend_from_slice(prefix);
    bytes.extend_from_slice(segment);
    for byte in &mut bytes {
        if *byte == 0 {
            *byte = b'\n';
        }
    }
    XmallocLineBuf::from_vec(bytes)
}

/// Pure Safe Rust builder joining register lines with `\n` separators (and trailing `\n` when
/// `linewise` is true) for `reovim_get_reg_contents`.
fn join_register_lines(lines: &[&[u8]], linewise: bool) -> XmallocLineBuf {
    let total: usize = lines
        .iter()
        .enumerate()
        .map(|(i, line)| line.len() + usize::from(linewise || i + 1 < lines.len()))
        .sum();
    let mut out = XmallocLineBuf::with_capacity(total);
    for (i, line) in lines.iter().enumerate() {
        out.push_slice(line);
        if linewise || i + 1 < lines.len() {
            out.push_slice(b"\n");
        }
    }
    out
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

    fn as_cstr_ptr(&self) -> *const u8 {
        self.bytes.as_deref().map_or(ptr::null(), <[u8]>::as_ptr)
    }
}

/// Safe Rust runtime state for register execution, macro recording, expression recursion,
/// last-written yank register, expression register buffer, and `TextYankPost` re-entrancy.
struct RegisterRuntimeState {
    last_executed: Cell<i32>,
    recording_name: Cell<i32>,
    expr_depth: Cell<i32>,
    yank_post_active: Cell<bool>,
    previous_reg: Cell<*mut YankRegister>,
    expr_line: RefCell<ExprLineBuffer>,
}

impl RegisterRuntimeState {
    const fn new() -> Self {
        Self {
            last_executed: Cell::new(0),
            recording_name: Cell::new(0),
            expr_depth: Cell::new(0),
            yank_post_active: Cell::new(false),
            previous_reg: Cell::new(ptr::null_mut()),
            expr_line: RefCell::new(ExprLineBuffer::new()),
        }
    }
}

pub(super) fn previous_reg_get() -> *mut YankRegister {
    REG_STATE.with(|s| s.previous_reg.get())
}

pub(super) fn previous_reg_set(reg: *mut YankRegister) {
    REG_STATE.with(|s| s.previous_reg.set(reg));
}

pub(super) fn with_expr_line_cstr<R>(f: impl FnOnce(Option<*const u8>) -> R) -> R {
    REG_STATE.with(|s| {
        let guard = s.expr_line.borrow();
        let ptr = guard.as_cstr_ptr();
        f((!ptr.is_null()).then_some(ptr))
    })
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
pub(crate) const ALTERNATE_NUMBER_OFFSET: usize = 768;
pub(crate) const BUFFER_NUMBER_OFFSET: usize = 0;
pub(crate) const FILENAME_OFFSET: usize = 176;
pub(crate) const OPERATOR_REGISTER_OFFSET: usize = 4;
#[allow(unused)]
pub mod reg_hf {
    use super::*;
    #[inline(always)]
    pub(crate) fn registers() -> *mut YankRegister {
        retired::registers_ptr()
    }
    #[inline(always)]
    pub(crate) fn empty() -> *mut YankRegister {
        retired::empty_register_ptr()
    }
    #[inline(always)]
    pub(crate) fn clipboard() -> *const c_void {
        (&raw const crate::input::clipboard::reovim_clipboard_host).cast()
    }
    #[inline(always)]
    pub(crate) fn current_window() -> *const *mut c_void {
        crate::startup::globals_retired::curwin
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn last_command() -> *const *mut u8 {
        crate::startup::globals_retired::last_cmdline
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn new_command() -> *mut *mut u8 {
        crate::startup::globals_retired::new_last_cmdline
            .get()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn visual_active() -> *const bool {
        crate::startup::globals_retired::VIsual_active
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn recorded() -> *mut i32 {
        crate::startup::globals_retired::reg_recorded.get().cast()
    }
    #[inline(always)]
    pub(crate) fn command_height() -> *const i64 {
        crate::startup::globals_retired::p_ch
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn recording_events() -> [i32; 3] {
        retired::RECORDING_EVENTS
    }
    #[inline(always)]
    pub(crate) fn current_buffer() -> *const *mut c_void {
        crate::startup::globals_retired::curbuf
            .get()
            .cast_const()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn missing_buffer_format() -> *const u8 {
        (&raw const crate::startup::globals_retired::e_nobufnr).cast()
    }
    #[inline(always)]
    pub(crate) fn multiline_error_text() -> *const u8 {
        c"E883: Search pattern and expression register may not contain two or more lines"
            .as_ptr()
            .cast()
    }
    #[inline(always)]
    pub(crate) fn execution_error_texts() -> [*const u8; 4] {
        [
            c"E748: No previously used register".as_ptr().cast(),
            (&raw const crate::startup::globals_retired::e_nolastcmd).cast(),
            (&raw const crate::startup::globals_retired::e_noinstext).cast(),
            (&raw const crate::startup::globals_retired::e_noprevre).cast(),
        ]
    }
}
pub(crate) mod host {
    use super::*;

    #[inline]
    pub(crate) fn recording_event(entering: bool) {
        // SAFETY: Single-threaded editor runtime; `curbuf` and autocommand dispatch are live.
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                reg_hf::recording_events()[usize::from(!entering)],
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *reg_hf::current_buffer(),
            );
        }
    }
    pub(crate) use crate::value::normal_mode::ident::reovim_find_ident_under_cursor as cursor_identifier;
    #[inline]
    pub(crate) fn command_line(first: i32, count: i32, indent: i32, _do_concat: bool) -> *mut u8 {
        // SAFETY: Single-threaded editor runtime; cmdline completion state is live.
        unsafe { crate::completion::boundary::reovim_getcmdline(first, count, indent) }
    }
    pub(crate) use crate::input::digraph::evaluate_string as evaluate;
    #[inline]
    pub(crate) fn cells(text: &[u8]) -> usize {
        // SAFETY: `text` is bounded by `text.len()` and width tables are live on the main thread.
        unsafe {
            let widths = crate::value::mbyte::retired::reovim_width_options();
            crate::unicode::reovim_string_cells(
                text.as_ptr(),
                text.len(),
                true,
                &widths,
                crate::options::host::unicode_property(),
                crate::options::retired::utf8proc_grapheme_break_stateful,
                *crate::options::host::arabic_shape() != 0
                    && *crate::options::host::terminal_bidi() == 0,
            )
        }
    }
    pub(crate) use crate::allocation::reovim_xrealloc as reallocate;
    #[inline]
    pub(crate) fn character_cells(text: &[u8]) -> i32 {
        if text.is_empty() || text[0] < 128 {
            return 1;
        }
        // SAFETY: `text` is non-empty and bounded by `text.len()`; width tables are live.
        unsafe {
            let widths = crate::value::mbyte::retired::reovim_width_options();
            crate::unicode::reovim_unicode_ptr2cells_len(
                text.as_ptr(),
                text.len() as i32,
                &widths,
                crate::options::host::unicode_property(),
            )
        }
    }
    pub(crate) use crate::message::reovim_emsg_invreg as invalid_register;
    pub(crate) use crate::value::window::reovim_buflist_findnr as buffer_number;
    pub(crate) use crate::value::window::reovim_buflist_findpat as buffer_pattern;
    #[inline]
    pub(crate) fn missing_buffer(number: i32) {
        // SAFETY: Single-threaded editor runtime; error format string and message output are live.
        unsafe {
            crate::message::typed_error_value(
                reg_hf::missing_buffer_format(),
                number_value(i64::from(number)),
                false,
            )
        }
    }
    #[inline]
    pub(crate) fn execution_error(kind: i32) {
        // SAFETY: Single-threaded editor runtime; static error texts and message output are live.
        unsafe {
            let index = if kind == 0 {
                0
            } else if kind == 1 {
                1
            } else if kind == 2 {
                2
            } else {
                3
            };
            crate::message::reovim_emsg((crate::input::prompt::prompt_hf::translate)(
                reg_hf::execution_error_texts()[index],
            ));
        }
    }
    pub(crate) use crate::command::ex_cmds_retired::retired_check_fname as check_filename;
    pub(crate) use crate::input::prompt::external_messages as ui_messages;
    pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_showmode as show_mode;
    pub(crate) use crate::value::window::reovim_getaltfname as alternate_filename;
    #[inline]
    pub(crate) fn cursor_line() -> *mut u8 {
        // SAFETY: Single-threaded editor runtime; `curwin`, `w_buffer`, and `w_cursor` are live.
        unsafe {
            let win = (*reg_hf::current_window()).cast::<u8>();
            let buffer = *win
                .add(crate::value::window::WIN_BUFFER)
                .cast::<*mut c_void>();
            let position = win
                .add(crate::input::buffer::WINDOW_CURSOR)
                .cast::<crate::value::mbyte::Position>();
            crate::storage::memline::reovim_ml_get_buf(buffer, (*position).line)
        }
    }
    pub(crate) use crate::storage::change::reovim_change_delete_characters as delete_characters;
    pub(crate) use crate::storage::undo::reovim_undo_save_cursor as save_cursor;
    #[inline]
    pub(crate) fn character_count(text: &CStr) -> i32 {
        // SAFETY: `text` is NUL-terminated and grapheme/arabic options are live on the main thread.
        unsafe {
            crate::text_unicode::reovim_text_clusters(
                text.as_ptr().cast(),
                0,
                false,
                crate::options::retired::utf8proc_grapheme_break_stateful,
                *crate::options::host::arabic_shape() != 0
                    && *crate::options::host::terminal_bidi() == 0,
            )
        }
    }
    #[inline]
    pub(crate) fn pointer_cells(text: &CStr) -> i32 {
        let bytes = text.to_bytes();
        let first = bytes.first().copied().unwrap_or(0);
        // SAFETY: `text` is NUL-terminated and chartab/width tables are live on the main thread.
        unsafe {
            if first < 128 {
                i32::from(*crate::value::expression::text::chartab().add(first as usize) & 7)
            } else {
                let widths = crate::value::mbyte::retired::reovim_width_options();
                crate::unicode::reovim_unicode_ptr2cells(
                    text.as_ptr().cast(),
                    &widths,
                    crate::options::host::unicode_property(),
                )
            }
        }
    }
    pub(crate) use crate::message::reovim_msg_outtrans_len as outtrans;
}
fn number_value(number: i64) -> crate::value::Value {
    crate::value::Value {
        kind: 1,
        lock: 0,
        data: crate::value::Payload { number },
    }
}
fn string_value(text: *const u8) -> crate::value::Value {
    crate::value::Value {
        kind: 2,
        lock: 0,
        data: crate::value::Payload {
            string: text.cast_mut(),
        },
    }
}
fn end_value() -> crate::value::Value {
    crate::value::Value {
        kind: 0,
        lock: 0,
        data: crate::value::Payload { number: 0 },
    }
}
fn format(out: &mut [u8], fmt: &CStr, args: &mut [crate::value::Value]) {
    // SAFETY: `out` is bounded by `out.len()`, `fmt` is NUL-terminated, and `args` is end-terminated.
    unsafe {
        crate::format::output::reovim_vsnprintf_typval(
            out.as_mut_ptr(),
            out.len(),
            fmt.as_ptr().cast(),
            ptr::null_mut(),
            args.as_mut_ptr(),
        );
    }
}
/// Parse leading ASCII decimal digits into `i32` (wrapping on overflow, matching C `atoi` for digits).
fn parse_ascii_digits_i32(bytes: &[u8]) -> i32 {
    let mut acc: i32 = 0;
    for &b in bytes {
        if !b.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add(i32::from(b - b'0'));
    }
    acc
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

/// Copy a block-yank line with leading/trailing space padding into `out` (which must have length
/// `start_spaces + text.len() + end_spaces + 1`), optionally trimming trailing ASCII blanks when
/// `exclude_spaces` is true. Returns the NUL-excluded byte length written.
fn copy_yank_block_line(
    out: &mut [u8],
    text: &[u8],
    start_spaces: usize,
    end_spaces: usize,
    exclude_spaces: bool,
) -> usize {
    let eff_end_spaces = if exclude_spaces { 0 } else { end_spaces };
    let text_len = if exclude_spaces {
        let mut trimmed = text.len();
        while trimmed > 0 && matches!(text[trimmed - 1], b' ' | b'\t') {
            trimmed -= 1;
        }
        trimmed
    } else {
        text.len()
    };
    out[..start_spaces].fill(b' ');
    let content_end = start_spaces + text_len;
    out[start_spaces..content_end].copy_from_slice(&text[..text_len]);
    let total = content_end + eff_end_spaces;
    out[content_end..total].fill(b' ');
    out[total] = 0;
    total
}
macro_rules! export {
    (safe $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export!(@emit [] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    ($name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $_h:ident, $body:block) => {
        export!(@emit [unsafe] $name, ($($arg:$typ),*) -> $ret, $body);
    };
    (@emit [$($uns:tt)*] $name:ident, ($($arg:ident:$typ:ty),*) -> $ret:ty, $body:block) => {
        /// # Safety
        /// Storage and arguments satisfy the corresponding native register contract.
        pub $($uns)* fn $name($($arg:$typ),*)->$ret {
            // SAFETY: Caller / single-threaded editor runtime upholds the native register contract.
            unsafe {$body}
        }
    };
}
fn index(name: i32) -> i32 {
    match name {
        48..=57 => name - 48,
        97..=122 => name - 97 + 10,
        65..=90 => name - 65 + 10,
        45 => 36,
        42 => 37,
        43 => 38,
        _ => -1,
    }
}
pub(super) fn name(index: i32) -> u8 {
    match index {
        -1 => 34,
        0..=9 => (index + 48) as u8,
        36 => 45,
        37 => 42,
        38 => 43,
        _ => (index + 97 - 10) as u8,
    }
}
fn empty(register: &YankRegister) -> bool {
    // SAFETY: When `register.lines` is non-null and `count == 1`, `lines[0]` is a valid `ApiString`.
    unsafe {
        register.lines.is_null()
            || register.count == 0
            || (register.count == 1 && register.motion == 0 && (*register.lines).size == 0)
    }
}
fn duplicate(text: &[u8]) -> *mut u8 {
    XmallocLineBuf::from_slice(text).into_xmalloc_cstr()
}
export!(safe reovim_get_unname_register,()->i32,h,{let prev=previous_reg_get();if prev.is_null() {-1} else {prev.offset_from(reg_hf::registers()) as i32}});
export!(safe reovim_get_y_register,(index:i32)->*mut YankRegister,h,{reg_hf::registers().add(index as usize)});
pub fn reovim_get_y_previous() -> *mut YankRegister {
    previous_reg_get()
}
export!(reovim_set_expr_line,(line:*mut u8)->(),h,{
    let content=if line.is_null() {None} else {Some(CStr::from_ptr(line.cast()).to_bytes())};
    REG_STATE.with(|s| s.expr_line.borrow_mut().set(content));
    crate::input::free(line.cast());
});
export!(safe reovim_get_expr_register,()->i32,h,{
    let line=host::command_line(61,0,0,true);
    if line.is_null() {return 0;}
    if *line==0 {crate::input::free(line.cast());} else {reovim_set_expr_line(line);}
    61
});
export!(safe reovim_get_expr_line,()->*mut u8,h,{
    let copy=REG_STATE.with(|s| {
        let guard=s.expr_line.borrow();
        guard.as_bytes().map(duplicate)
    });
    let Some(copy)=copy else {return ptr::null_mut();};
    let Some(_guard)=ExprDepthGuard::try_enter() else {return copy;};
    let result=host::evaluate(CStr::from_ptr(copy.cast()),true,false);
    crate::input::free(copy.cast());result
});
pub fn reovim_get_expr_line_src() -> *mut u8 {
    REG_STATE.with(|s| {
        let guard = s.expr_line.borrow();
        guard.as_bytes().map_or(ptr::null_mut(), duplicate)
    })
}
/// Classify whether `register` is a valid yank register name for reading or writing.
fn is_valid_yank_register(register: i32, writing: bool) -> bool {
    matches!(register, 48..=57 | 65..=90 | 97..=122 | 35 | 34 | 45 | 95 | 42 | 43)
        || (!writing && matches!(register, 47 | 46 | 37 | 58 | 61))
}

/// Parse a Vim register type string (`""`, `"v"`, `"c"`, `"V"`, `"l"`, `"b"`, `"\x16"`, `"b10"`, ...)
/// into `(motion, width)` where `motion` is `-1` (auto), `0` (charwise), `1` (linewise), or `2` (blockwise).
fn parse_yankreg_type(regtype: &[u8]) -> Option<(i32, i32)> {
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

/// Encode `restart_edit` state into NUL-terminated key bytes for typeahead re-entry.
fn reedit_typebuf_bytes(restart: i32) -> [u8; 3] {
    let mut bytes = [0u8; 3];
    if restart == 86 {
        bytes[0] = b'g';
        bytes[1] = b'R';
    } else {
        bytes[0] = if restart == 73 { b'i' } else { restart as u8 };
    }
    bytes
}

pub fn reovim_valid_yank_reg(register: i32, writing: bool) -> bool {
    is_valid_yank_register(register, writing)
}
pub fn reovim_get_default_register_name() -> i32 {
    let mut name = 0;
    super::clipboard::reovim_clipboard_adjust(&mut name, true, false);
    name
}
export!(reovim_op_reg_iter,(iterator:*const c_void,registers:*const YankRegister,output_name:*mut u8,output:*mut YankRegister,unnamed:*mut bool)->*const c_void,h,{
    *output_name=0;
    let mut current=if iterator.is_null() {registers} else {iterator.cast::<YankRegister>()};
    while current.offset_from(registers)<37 && empty(&*current) {current=current.add(1);}
    if current.offset_from(registers)==37 || empty(&*current) {return ptr::null();}
    *output_name=name(current.offset_from(registers) as i32);*output= *current;*unnamed=current==previous_reg_get();
    current=current.add(1);
    while current.offset_from(registers)<37 {if !empty(&*current) {return current.cast();}current=current.add(1);}
    ptr::null()
});
export!(reovim_op_global_reg_iter,(iterator:*const c_void,name:*mut u8,output:*mut YankRegister,unnamed:*mut bool)->*const c_void,h,{
    reovim_op_reg_iter(iterator,reg_hf::registers(),name,output,unnamed)
});
export!(safe reovim_op_reg_amount,()->usize,h,{(0..37).filter(|&index|!empty(&*reg_hf::registers().add(index))).count()});
export!(reovim_op_reg_set,(name:i8,value:YankRegister,unnamed:bool)->bool,h,{
    let index=index(name as i32);if index== -1 {return false;}
    let target=reg_hf::registers().add(index as usize);reovim_free_register(target);*target=value;
    if unnamed {previous_reg_set(target);}true
});
export!(safe reovim_op_reg_get,(name:i8)->*const YankRegister,h,{
    let index=index(name as i32);if index== -1 {ptr::null()} else {reg_hf::registers().add(index as usize)}
});
export!(safe reovim_op_reg_set_previous,(name:i8)->bool,h,{
    let index=index(name as i32);if index== -1 {return false;}previous_reg_set(reg_hf::registers().add(index as usize));true
});
export!(reovim_update_yankreg_width,(register:*mut YankRegister)->(),h,{
    if (*register).motion==2 {
        let mut width=0usize;
        for index in 0..(*register).count {let line= *(*register).lines.add(index);width=width.max(host::cells(if line.data.is_null() || line.size==0 { &[] } else { core::slice::from_raw_parts(line.data,line.size) }));}
        debug_assert!(width<=i32::MAX as usize);(*register).width=(*register).width.max(width as i32-1);
    }
});
export!(safe reovim_get_yank_register,(name:i32,mode:i32)->*mut YankRegister,h,{
    let mut result=ptr::null_mut();
    if (mode==0 || mode==2) && super::clipboard::reovim_clipboard_get(name,&mut result,false) {return result;}
    if mode==2 && matches!(name,42|43) {return reg_hf::empty();}
    let prev=previous_reg_get();
    if mode!=1 && matches!(name,0|34|42|43) && !prev.is_null() {return prev;}
    let index=index(name).max(0);result=reg_hf::registers().add(index as usize);
    if mode==1 {previous_reg_set(result);}result
});
export!(reovim_yank_register_mline,(name:i32,register:*mut *mut YankRegister)->bool,h,{
    *register=ptr::null_mut();if (name!=0 && !reovim_valid_yank_reg(name,false)) || name==95 {return false;}
    *register=reovim_get_yank_register(name,0);(**register).motion==1
});
export!(safe reovim_copy_register,(name:i32)->*mut YankRegister,h,{
    let source=reovim_get_yank_register(name,0);
    let result=crate::input::allocate(core::mem::size_of::<YankRegister>()).cast::<YankRegister>();*result= *source;
    if (*result).count==0 {(*result).lines=ptr::null_mut();}
    else {
        (*result).lines=crate::input::allocate((*result).count*core::mem::size_of::<ApiString>()).cast();
        for index in 0..(*result).count {
            let line= *(*source).lines.add(index);
            *(*result).lines.add(index)=if line.data.is_null() {ApiString {data:ptr::null_mut(),size:0}} else {ApiString {data:duplicate(core::slice::from_raw_parts(line.data,line.size)),size:line.size}};
        }
    }
    result
});
export!(safe reovim_shift_delete_registers,(append:bool)->(),h,{
    reovim_free_register(reg_hf::registers().add(9));
    let regs = core::slice::from_raw_parts_mut(reg_hf::registers(), 10);
    shift_delete_register_slots(regs);
    if !append {previous_reg_set(reg_hf::registers().add(1));}(*reg_hf::registers().add(1)).lines=ptr::null_mut();
});
export!(safe reovim_clear_registers,()->(),h,{for index in 0..39 {reovim_free_register(reg_hf::registers().add(index));}});
export!(reovim_free_register,(register:*mut YankRegister)->(),h,{
    crate::input::free((*register).additional);(*register).additional=ptr::null_mut();
    if (*register).lines.is_null() {return;}
    for index in (0..(*register).count).rev() {
        let line=(*register).lines.add(index);crate::input::free((*line).data.cast());
        (*line).data=ptr::null_mut();(*line).size=0;
    }
    crate::input::free((*register).lines.cast());(*register).lines=ptr::null_mut();
});
export!(reovim_prepare_yankreg_from_object,(register:*mut YankRegister,regtype:ApiString,_lines:usize)->bool,h,{
    let slice = if regtype.data.is_null() {
        &[]
    } else {
        core::slice::from_raw_parts(regtype.data, regtype.size)
    };
    let Some((motion, width)) = parse_yankreg_type(slice) else {
        return false;
    };
    (*register).motion = motion;
    (*register).width = width;
    (*register).additional = ptr::null_mut();
    (*register).timestamp = 0;
    true
});
export!(reovim_finish_yankreg_from_object,(register:*mut YankRegister,clipboard_adjust:bool)->(),h,{
    let last_empty = (*register).count > 0 && (*(*register).lines.add((*register).count - 1)).size == 0;
    let (motion, count) = finish_yankreg_plan((*register).motion, (*register).count, last_empty, clipboard_adjust);
    (*register).motion = motion;
    (*register).count = count;
    reovim_update_yankreg_width(register);
});

export!(reovim_stuff_yank,(name:i32,text:*mut u8)->i32,h,{
    if name!=0 && !reovim_valid_yank_reg(name,true) {crate::input::free(text.cast());return 0;}
    if name==95 {crate::input::free(text.cast());return 1;}
    let length=CStr::from_ptr(text.cast()).count_bytes();
    let register=reovim_get_yank_register(name,1);
    if matches!(name,65..=90) && !(*register).lines.is_null() {
        let line=(*register).lines.add((*register).count-1);
        let existing = core::slice::from_raw_parts((*line).data, (*line).size);
        let suffix = core::slice::from_raw_parts(text, length);
        let built = build_appended_reg_line(existing, suffix);
        let total = built.len();
        let copy = built.into_xmalloc_cstr();
        crate::input::free(text.cast());crate::input::free((*line).data.cast());
        *line=ApiString {data:copy,size:total};
    } else {
        reovim_free_register(register);(*register).additional=ptr::null_mut();
        (*register).lines=crate::input::allocate(core::mem::size_of::<ApiString>()).cast();
        *(*register).lines=ApiString {data:text,size:length};(*register).count=1;(*register).motion=0;
    }
    (*register).timestamp=crate::os_time::entry_os_time();1
});
export!(reovim_init_write_reg,(name:i32,previous:*mut *mut YankRegister,append:bool)->*mut YankRegister,h,{
    if !reovim_valid_yank_reg(name,true) {host::invalid_register(name);return ptr::null_mut();}
    *previous=previous_reg_get();
    let register=reovim_get_yank_register(name,1);
    if !matches!(name,65..=90) && !append {reovim_free_register(register);}
    register
});
export!(reovim_finish_write_reg,(name:i32,register:*mut YankRegister,previous:*mut YankRegister)->(),h,{
    super::clipboard::reovim_clipboard_set(name, &*register);if name!=34 {previous_reg_set(previous);}
});
export!(reovim_str_to_reg,(register:*mut YankRegister,motion:i32,text:*const u8,length:usize,block_width:i32,list:bool)->(),h,{
    if (*register).lines.is_null() {(*register).count=0;}
    let text_slice = if !list && length > 0 {
        core::slice::from_raw_parts(text, length)
    } else {
        &[]
    };
    let motion = resolve_str_to_reg_motion(motion, list, text_slice);
    let mut added=0usize;let mut extra_line=false;let mut append=false;
    if list {
        let mut lines=text.cast::<*mut u8>();while !(*lines).is_null() {added+=1;lines=lines.add(1);}
    } else {
        added=core::slice::from_raw_parts(text,length).iter().filter(|&&byte|byte==10).count();
        if motion==0 || length==0 || *text.add(length-1)!=10 {extra_line=true;added+=1;}
        if (*register).count>0 && (*register).motion==0 {append=true;added-=1;}
    }
    if (*register).count+added==0 {
        crate::input::free((*register).lines.cast());(*register).lines=ptr::null_mut();return;
    }
    (*register).lines=host::reallocate((*register).lines.cast(),((*register).count+added)*core::mem::size_of::<ApiString>()).cast();
    let lines=(*register).lines;let mut line_number=(*register).count;let mut max_width=0usize;
    if list {
        let mut source=text.cast::<*mut u8>();
        while !(*source).is_null() {
            let length=CStr::from_ptr((*source).cast()).count_bytes();
            let src_slice = if length==0 || (*source).is_null() { &[] } else { core::slice::from_raw_parts(*source,length) };
            *lines.add(line_number)=ApiString {data:duplicate(src_slice),size:length};
            if motion==2 {max_width=max_width.max(host::cells(src_slice));}
            line_number+=1;source=source.add(1);
        }
    } else {
        let mut start=0usize;
        while start<length+usize::from(extra_line) {
            let mut end=start;let mut width=0i32;
            while end<length {
                if *text.add(end)==10 {break;}
                if motion==2 {width=width.wrapping_add(host::character_cells(if length<=end { &[] } else { core::slice::from_raw_parts(text.add(end),length-end) }));}
                end+=if *text.add(end)==0 {1} else {crate::utf8::reovim_utf_ptr2len_len(text.add(end),(length-end) as i32) as usize};
            }
            let line_length=end-start;max_width=max_width.max(width as usize);
            let prefix_slice = if append {
                line_number -= 1;
                let prev = *lines.add(line_number);
                core::slice::from_raw_parts(prev.data, prev.size)
            } else {
                &[][..]
            };
            let seg_slice = if line_length > 0 {
                core::slice::from_raw_parts(text.add(start), line_length)
            } else {
                &[][..]
            };
            let built = build_str_to_reg_line(prefix_slice, seg_slice);
            let size = built.len();
            let copy = built.into_xmalloc_cstr();
            if append {crate::input::free((*lines.add(line_number)).data.cast());append=false;}
            *lines.add(line_number)=ApiString {data:copy,size};
            start+=line_length+1;line_number+=1;
        }
    }
    (*register).motion=motion;(*register).count=line_number;
    crate::input::free((*register).additional);(*register).additional=ptr::null_mut();
    (*register).timestamp=crate::os_time::entry_os_time();
    (*register).width=if motion==2 {if block_width== -1 {max_width as i32-1} else {block_width}} else {0};
});

export!(reovim_write_reg_contents_ex,(name:i32,text:*const u8,length:isize,append:bool,motion:i32,width:i32)->(),h,{
    let length=if length<0 {CStr::from_ptr(text.cast()).count_bytes()} else {length as usize};
    if name==47 {crate::search::patterns::reovim_set_last_search_pat(text, 0, 1, true);return;}
    if name==35 {
        let buffer=if (*text).is_ascii_digit() {
            let number=parse_ascii_digits_i32(core::slice::from_raw_parts(text,length));let buffer=host::buffer_number(number);
            if buffer.is_null() {host::missing_buffer(number);}buffer
        } else {host::buffer_number(host::buffer_pattern(text,text.add(length),true,false,false))};
        if !buffer.is_null() {
            *(*reg_hf::current_window()).cast::<u8>().add(ALTERNATE_NUMBER_OFFSET).cast::<i32>()=
                *buffer.cast::<u8>().add(BUFFER_NUMBER_OFFSET).cast::<i32>();
        }
        return;
    }
    if name==61 {
        let slice=if length==0 {&[][..]} else {core::slice::from_raw_parts(text,length)};
        REG_STATE.with(|s| s.expr_line.borrow_mut().write(slice,append));
        return;
    }
    if name==95 {return;}
    let mut previous=ptr::null_mut();let register=reovim_init_write_reg(name,&mut previous,append);
    if register.is_null() {return;}
    reovim_str_to_reg(register,motion,text,length,width,false);
    reovim_finish_write_reg(name,register,previous);
});
export!(reovim_write_reg_contents,(name:i32,text:*const u8,length:isize,append:i32)->(),h,{
    reovim_write_reg_contents_ex(name,text,length,append!=0,-1,-1);
});
export!(reovim_write_reg_contents_lst,(name:i32,strings:*mut *mut u8,append:bool,motion:i32,width:i32)->(),h,{
    if matches!(name,47|61) {
        let text=if (*strings).is_null() {c"".as_ptr().cast::<u8>()}
            else {if !(*strings.add(1)).is_null() {crate::message::reovim_emsg((crate::input::prompt::prompt_hf::translate)(reg_hf::multiline_error_text()));return;}*strings};
        reovim_write_reg_contents_ex(name,text,-1,append,motion,width);return;
    }
    if name==95 {return;}
    let mut previous=ptr::null_mut();let register=reovim_init_write_reg(name,&mut previous,append);
    if register.is_null() {return;}
    // The list branch does not inspect length. Preserve the native call argument.
    let length=CStr::from_ptr(strings.cast()).count_bytes();
    reovim_str_to_reg(register,motion,strings.cast(),length,width,true);
    reovim_finish_write_reg(name,register,previous);
});
export!(reovim_get_reg_type,(name:i32,width:*mut i32)->i32,h,{
    if is_charwise_special_reg(name) {return 0;}
    if name!=0 && !reovim_valid_yank_reg(name,false) {return -1;}
    let register=reovim_get_yank_register(name,0);
    if (*register).lines.is_null() {return -1;}
    if !width.is_null() && (*register).motion==2 {*width=(*register).width;}
    (*register).motion
});

export!(reovim_get_reg_wrap_one_line,(text:*mut u8,flags:i32)->*mut c_void,h,{
    if flags & 4==0 {return text.cast();}
    let list=crate::value::reovim_tv_list_alloc(1);
    crate::value::reovim_tv_list_append_allocated_string(list,text);list.cast()
});
export!(safe reovim_get_reg_contents,(name:i32,flags:i32)->*mut c_void,h,{
    if name==61 {
        if flags & 1!=0 {return ptr::null_mut();}
        let expression=if flags & 2!=0 {reovim_get_expr_line_src()} else {reovim_get_expr_line()};
        return reovim_get_reg_wrap_one_line(expression,flags);
    }
    let name=if name==64 {34} else {name};
    if name!=0 && !reovim_valid_yank_reg(name,false) {return ptr::null_mut();}
    let mut text=ptr::null_mut();let mut allocated=false;
    if reovim_get_spec_reg(name,&mut text,&mut allocated,false) {
        if text.is_null() {return ptr::null_mut();}
        if !allocated {text=duplicate(CStr::from_ptr(text.cast()).to_bytes());}
        return reovim_get_reg_wrap_one_line(text,flags);
    }
    let register=reovim_get_yank_register(name,2);
    if (*register).lines.is_null() {return ptr::null_mut();}
    if flags & 4!=0 {
        let list=crate::value::reovim_tv_list_alloc((*register).count as isize);
        for index in 0..(*register).count {
            let line= *(*register).lines.add(index);
            crate::value::reovim_tv_list_append_string(list,line.data,line.size as i32 as isize);
        }
        return list.cast();
    }
    let reg_lines = core::slice::from_raw_parts((*register).lines, (*register).count);
    let slices: Vec<&[u8]> = reg_lines
        .iter()
        .map(|line| core::slice::from_raw_parts(line.data, line.size))
        .collect();
    join_register_lines(&slices, (*register).motion == 1)
        .into_xmalloc_cstr()
        .cast()
});
export!(safe reovim_put_reedit_in_typebuf,(silent:i32)->(),h,{
    let restart = reovim_base::editor_globals::restart_edit();
    if restart == 0 {
        return;
    }
    let mut bytes = reedit_typebuf_bytes(restart);
    if super::buffer::reovim_ins_typebuf(bytes.as_mut_ptr(), -1, 0, true, silent != 0) == 1 {
        reovim_base::editor_globals::set_restart_edit(0);
    }
});
export!(reovim_put_in_typebuf,(text:*mut u8,escape:bool,colon:bool,silent:i32)->i32,h,{
    let mut result=1;
    reovim_put_reedit_in_typebuf(silent);
    if colon {result=super::buffer::reovim_ins_typebuf(c"\n".as_ptr().cast_mut().cast(),-1,0,true,silent!=0);}
    if result==1 {
        let value=if escape {crate::text_unicode::reovim_text_escape_keys(text,128,254,88,crate::options::retired::xmalloc)} else {text};
        result=if value.is_null() {0}
            else {super::buffer::reovim_ins_typebuf(value,if escape {-1} else {0},0,true,silent!=0)};
        if escape {crate::input::free(value.cast());}
    }
    if colon && result==1 {result=super::buffer::reovim_ins_typebuf(c":".as_ptr().cast_mut().cast(),-1,0,true,silent!=0);}
    result
});
export!(reovim_execreg_line_continuation,(lines:*mut ApiString,index:*mut usize)->*mut u8,h,{
    let end = *index;
    debug_assert!(end > 0);
    let mut start = end;
    let mut array = crate::garray::GArray {
        len: 0,
        maxlen: 0,
        itemsize: 1,
        growsize: 400,
        data: ptr::null_mut(),
    };
    loop {
        start -= 1;
        if start == 0 {
            break;
        }
        let cur = *lines.add(start);
        let cur_bytes = core::slice::from_raw_parts(cur.data, cur.size);
        if !is_continuation_line(cur_bytes) {
            break;
        }
    }
    let first = *lines.add(start);
    crate::garray::reovim_ga_concat_len(&mut array, first.data, first.size);
    for position in start + 1..=end {
        let line = *lines.add(position);
        let line_bytes = core::slice::from_raw_parts(line.data, line.size);
        if let Some(rest) = strip_continuation_prefix(line_bytes) {
            if array.len > 400 {
                array.growsize = array.len.min(8000);
            }
            crate::garray::reovim_ga_concat_len(&mut array, rest.as_ptr(), rest.len());
        }
    }
    crate::garray::reovim_ga_append(&mut array, 0);
    let result = duplicate(if array.len <= 0 || array.data.is_null() { &[] } else { core::slice::from_raw_parts(array.data, array.len as usize) });
    crate::garray::clear(&mut array);
    *index = start;
    result
});

export!(safe reovim_do_execreg,(name:i32,colon:i32,add_newline:i32,silent:i32)->i32,h,{
    let name=if name==64 {
        let last = REG_STATE.with(|s| s.last_executed.get());
        if last==0 {host::execution_error(0);return 0;}
        last
    } else {name};
    if matches!(name,37|35) || !reovim_valid_yank_reg(name,false) {host::invalid_register(name);return 0;}
    REG_STATE.with(|s| s.last_executed.set(name));
    if name==95 {return 1;}
    if name==58 {
        if (*reg_hf::last_command()).is_null() {host::execution_error(1);return 0;}
        crate::input::free((*reg_hf::new_command()).cast());*reg_hf::new_command()=ptr::null_mut();
        let escaped=crate::text_unicode::reovim_text_escape(*reg_hf::last_command(),
            c"\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1a\x1b\x1c\x1d\x1e\x1f".as_ptr().cast(),
            22,false,crate::options::retired::rem_backslash,crate::options::retired::utf8proc_grapheme_break_stateful,*crate::options::host::arabic_shape()!=0 && *crate::options::host::terminal_bidi()==0,crate::options::retired::xmalloc);
        let text=if *reg_hf::visual_active() && CStr::from_ptr(escaped.cast()).to_bytes().starts_with(b"'<,'>") {escaped.add(5)} else {escaped};
        let result=reovim_put_in_typebuf(text,true,true,silent);crate::input::free(escaped.cast());return result;
    }
    if name==61 || name==46 {
        let text=if name==61 {reovim_get_expr_line()} else {super::edit::reovim_get_last_insert_save()};
        if text.is_null() {if name==46 {host::execution_error(2);}return 0;}
        let result=reovim_put_in_typebuf(text,name==61,colon!=0,silent);crate::input::free(text.cast());return result;
    }
    let register=reovim_get_yank_register(name,0);if (*register).lines.is_null() {return 0;}
    let remap=if colon!=0 {-1} else {0};reovim_put_reedit_in_typebuf(silent);
    let mut index=(*register).count;
    while index!=0 {
        index-=1;
        if ((*register).motion==1 || index<(*register).count-1 || add_newline!=0)
            && super::buffer::reovim_ins_typebuf(c"\n".as_ptr().cast_mut().cast(),remap,0,true,silent!=0)==0 {return 0;}
        let mut text=(*(*register).lines.add(index)).data;let mut allocated=false;
        if colon != 0 && index > 0 {
            let line = *(*register).lines.add(index);
            let line_bytes = core::slice::from_raw_parts(line.data, line.size);
            if is_continuation_line(line_bytes) {
                text = reovim_execreg_line_continuation((*register).lines, &mut index);
                allocated = true;
            }
        }
        let escaped=crate::text_unicode::reovim_text_escape_keys(text,128,254,88,crate::options::retired::xmalloc);
        if allocated {crate::input::free(text.cast());}
        let result=super::buffer::reovim_ins_typebuf(escaped,remap,0,true,silent!=0);
        crate::input::free(escaped.cast());if result==0 {return 0;}
        if colon!=0 && super::buffer::reovim_ins_typebuf(c":".as_ptr().cast_mut().cast(),remap,0,true,silent!=0)==0 {return 0;}
    }
    reovim_base::editor_globals::set_reg_executing(if name==0 {34} else {name});reovim_base::editor_globals::set_pending_end_reg_executing(0);1
});

export!(safe reovim_do_record,(character:i32)->i32,h,{
    if reovim_base::editor_globals::reg_recording()==0 {
        if !matches!(character,48..=57|65..=90|97..=122|34) {return 0;}
        reovim_base::editor_globals::set_reg_recording(character);host::show_mode();REG_STATE.with(|s| s.recording_name.set(character));
        host::recording_event(true);return 1;
    }
    use crate::value::expression::evaluator::parser::{reovim_get_v_event,reovim_restore_v_event};

    let mut saved = crate::input::empty_saved_event();
    let event=reovim_get_v_event(&mut saved);
    let text=super::buffer::reovim_get_recorded();
    if !text.is_null() {
        crate::text_unicode::reovim_text_unescape_keys(text,128,254,88);
        crate::value::reovim_tv_dict_add_str_len(event,c"regcontents".as_ptr().cast(),11,text,-1);
    }
    let rec_name = REG_STATE.with(|s| s.recording_name.get());
    let register_name=[rec_name as u8,0];
    crate::value::reovim_tv_dict_add_str_len(event,c"regname".as_ptr().cast(),7,register_name.as_ptr(),-1);
    crate::value::reovim_tv_dict_set_keys_readonly(event);
    host::recording_event(false);reovim_restore_v_event(event,&mut saved);
    *reg_hf::recorded()= reovim_base::editor_globals::reg_recording();reovim_base::editor_globals::set_reg_recording(0);
    if *reg_hf::command_height()==0 || host::ui_messages() {host::show_mode();} else {crate::message::reovim_msg(c"".as_ptr().cast(), 0);}
    if text.is_null() {return 0;}
    let previous=previous_reg_get();let result=reovim_stuff_yank(REG_STATE.with(|s| s.recording_name.get()),text);
    previous_reg_set(previous);result
});

export!(reovim_get_spec_reg,(name:i32,output:*mut *mut u8,allocated:*mut bool,error:bool)->bool,h,{
    *output=ptr::null_mut();*allocated=false;
    match name {
        37=>{if error {host::check_filename();}*output= *(*reg_hf::current_buffer()).cast::<u8>().add(FILENAME_OFFSET).cast::<*mut u8>();}
        35=>*output=host::alternate_filename(error),
        61=>{*output=reovim_get_expr_line();*allocated=true;}
        58=>{if (*reg_hf::last_command()).is_null() && error {host::execution_error(1);}*output= *reg_hf::last_command();}
        47=>{if retired::last_search_pat().is_null() && error {host::execution_error(3);}*output=retired::last_search_pat();}
        46=>{*output=super::edit::reovim_get_last_insert_save();*allocated=true;if (*output).is_null() && error {host::execution_error(2);}}
        6|16=>{
            if !error {return false;}
            *output=retired::file_name_at_cursor(1|4|if name==16 {2} else {0},1,ptr::null_mut());*allocated=true;
        }
        23|1=>{
            if !error {return false;}
            let length=host::cursor_identifier(output,if name==23 {1|2} else {2},ptr::null_mut());
            *output=if length!=0 {duplicate(core::slice::from_raw_parts(*output,length))} else {ptr::null_mut()};*allocated=true;
        }
        12=>{if !error {return false;}*output=host::cursor_line();}
        95=>*output=c"".as_ptr().cast_mut().cast(),
        _=>return false,
    }
    true
});

export!(safe reovim_cmdline_paste_reg,(name:i32,literal:bool,remove_newline:bool)->bool,h,{
    let literal=literal || matches!(name,42|43|48..=57|65..=90|97..=122);
    let register=reovim_get_yank_register(name,0);if (*register).lines.is_null() {return false;}
    let mut index=0;
    while index<(*register).count {
        crate::completion::reovim_cmdline_paste_str((*(*register).lines.add(index)).data,literal);
        if index<(*register).count-1 && !remove_newline {
            crate::completion::reovim_cmdline_paste_str(c"\r".as_ptr().cast(),literal);
        }
        super::os::reovim_os_breakcheck();if *crate::input::input_hf::interrupted() {return false;}index+=1;
    }
    true
});
export!(reovim_insert_reg,(name:i32,register:*mut YankRegister,literal:bool)->i32,h,{
    let literal=literal || matches!(name,42|43|48..=57|65..=90|97..=122);
    super::os::reovim_os_breakcheck();if *crate::input::input_hf::interrupted() {return 0;}
    if name!=0 && !reovim_valid_yank_reg(name,false) {return 0;}
    if name==46 {return super::edit::text::reovim_stuff_inserted(0,1,1);}
    let mut text=ptr::null_mut();let mut allocated=false;
    if reovim_get_spec_reg(name,&mut text,&mut allocated,true) {
        if text.is_null() {return 0;}
        super::buffer::reovim_stuffescaped(text,literal);
        if allocated {crate::input::free(text.cast());}return 1;
    }
    let register=if register.is_null() {reovim_get_yank_register(name,0)} else {register};
    if (*register).lines.is_null() {return 0;}
    let mut index=0;
    while index<(*register).count {
        if name==45 && (*register).motion==0 {
            let mut direction= -1;
            if *crate::options::host::state() & 0x100!=0 {
                if host::save_cursor()==0 {return 0;}
                host::delete_characters(host::character_count(CStr::from_ptr((*(*register).lines).data.cast())),1);
                let position= *(*reg_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>();
                if super::edit::motion::reovim_oneright()==0 {direction=1;}
                *(*reg_hf::current_window()).cast::<u8>().add(crate::input::buffer::WINDOW_CURSOR).cast::<crate::value::mbyte::Position>()=position;
            }
            super::buffer::reovim_AppendCharToRedobuff(18);
            super::buffer::reovim_AppendCharToRedobuff(name);
            put::reovim_do_put(name,ptr::null_mut(),direction,1,2);
        } else {
            super::buffer::reovim_stuffescaped((*(*register).lines.add(index)).data,literal);
            if (*register).motion==1 || index<(*register).count-1 {super::buffer::reovim_stuffcharReadbuff(10);}
        }
        index+=1;
    }
    1
});
export!(reovim_yank_copy_line,(register:*mut YankRegister,block:*mut BlockDefinition,index:usize,exclude_spaces:bool)->(),h,{
    if exclude_spaces {(*block).end_spaces=0;}
    let start_spaces=(*block).start_spaces as usize;
    let end_spaces=(*block).end_spaces as usize;
    let text_len=(*block).text_length as usize;
    let length=start_spaces+end_spaces+text_len;
    let output=crate::input::allocate(length+1).cast::<u8>();
    (*(*register).lines.add(index)).data=output;
    let src=if text_len==0 {&[][..]} else {core::slice::from_raw_parts((*block).text,text_len)};
    let dst=core::slice::from_raw_parts_mut(output,length+1);
    (*(*register).lines.add(index)).size=copy_yank_block_line(dst,src,start_spaces,end_spaces,exclude_spaces);
});
export!(reovim_dis_msg,(text:*const u8,skip_escape:bool)->(),h,{
    let mut remaining= *crate::input::input_hf::columns()-6;let mut text=text;
    while *text!=0 && !(*text==27 && skip_escape && *text.add(1)==0) {
        remaining-=host::pointer_cells(CStr::from_ptr(text.cast()));if remaining<0 {break;}
        let length=crate::grapheme::reovim_cluster_len(text,0,false,crate::options::retired::utf8proc_grapheme_break_stateful,*crate::options::host::arabic_shape()!=0 && *crate::options::host::terminal_bidi()==0);
        let length=length.max(1);host::outtrans(text,length,0,false);text=text.add(length as usize);
    }
    super::os::reovim_os_breakcheck();
});
export!(reovim_op_yank,(operator:*mut c_void,message:bool)->bool,h,{
    let name= *operator.cast::<u8>().add(OPERATOR_REGISTER_OFFSET).cast::<i32>();
    if name!=0 && !reovim_valid_yank_reg(name,true) {super::reader::reovim_beep_flush();return false;}
    if name==95 {return true;}
    let register=reovim_get_yank_register(name,1);
    controller::reovim_op_yank_reg(operator.cast(),message,register,matches!(name,65..=90));
    let name= *operator.cast::<u8>().add(OPERATOR_REGISTER_OFFSET).cast::<i32>();
    super::clipboard::reovim_clipboard_set(name, &*register);controller::reovim_do_autocmd_textyankpost(operator.cast(),register);true
});

pub(crate) use reovim_get_default_register_name as get_default_register_name;
pub(crate) use reovim_op_global_reg_iter as op_global_reg_iter;
pub(crate) use reovim_op_reg_get as op_reg_get;
pub(crate) use reovim_op_reg_set as op_reg_set;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn register_index_and_name_roundtrip() {
        assert_eq!(name(-1), b'"');
        for d in 0..=9 {
            let ch = b'0' + d as u8;
            assert_eq!(index(i32::from(ch)), d);
            assert_eq!(name(d), ch);
        }
        for i in 0..26 {
            let lower = b'a' + i as u8;
            let upper = b'A' + i as u8;
            assert_eq!(index(i32::from(lower)), 10 + i);
            assert_eq!(index(i32::from(upper)), 10 + i);
            assert_eq!(name(10 + i), lower);
        }
        assert_eq!(index(i32::from(b'-')), 36);
        assert_eq!(name(36), b'-');
        assert_eq!(index(i32::from(b'*')), 37);
        assert_eq!(name(37), b'*');
        assert_eq!(index(i32::from(b'+')), 38);
        assert_eq!(name(38), b'+');
        assert_eq!(index(i32::from(b'@')), -1);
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
        assert_eq!(reedit_typebuf_bytes(86), [b'g', b'R', 0]);
        assert_eq!(reedit_typebuf_bytes(73), [b'i', 0, 0]);
        assert_eq!(reedit_typebuf_bytes(i32::from(b'a')), [b'a', 0, 0]);
    }

    #[test]
    fn parse_ascii_digits_and_motion_resolution() {
        assert_eq!(parse_ascii_digits_i32(b"42foo"), 42);
        assert_eq!(parse_ascii_digits_i32(b"0"), 0);
        assert_eq!(parse_ascii_digits_i32(b"abc"), 0);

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
    fn copy_yank_block_line_padding_and_trimming() {
        let mut out = [0xFFu8; 16];
        let len = copy_yank_block_line(&mut out, b"ab \t", 2, 3, false);
        assert_eq!(len, 9);
        assert_eq!(&out[..=len], b"  ab \t   \0");

        let mut out2 = [0xFFu8; 16];
        let len2 = copy_yank_block_line(&mut out2, b"ab \t", 2, 3, true);
        assert_eq!(len2, 4);
        assert_eq!(&out2[..=len2], b"  ab\0");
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
        assert!(buf.as_cstr_ptr().is_null());

        buf.write(b"1 + ", false);
        assert_eq!(buf.as_bytes(), Some(&b"1 + "[..]));
        assert!(!buf.as_cstr_ptr().is_null());

        buf.write(b"2", true);
        assert_eq!(buf.as_bytes(), Some(&b"1 + 2"[..]));

        buf.write(b"42", false);
        assert_eq!(buf.as_bytes(), Some(&b"42"[..]));

        buf.set(None);
        assert_eq!(buf.as_bytes(), None);
        assert!(buf.as_cstr_ptr().is_null());
    }

    #[test]
    fn register_line_builders_and_delete_slot_shift_are_pure_safe_rust() {
        let appended = build_appended_reg_line(b"foo", b"bar");
        assert_eq!(appended.as_slice(), b"foobar");

        let converted = build_str_to_reg_line(b"pre\0", b"a\0b");
        assert_eq!(converted.as_slice(), b"pre\na\nb");

        let charwise = join_register_lines(&[b"one", b"two", b"three"], false);
        assert_eq!(charwise.as_slice(), b"one\ntwo\nthree");

        let linewise = join_register_lines(&[b"one", b"two"], true);
        assert_eq!(linewise.as_slice(), b"one\ntwo\n");

        let mut regs = [YankRegister {
            lines: core::ptr::null_mut(),
            count: 0,
            motion: 0,
            width: 0,
            timestamp: 0,
            additional: core::ptr::null_mut(),
        }; 10];
        for (i, r) in regs.iter_mut().enumerate() {
            r.timestamp = i as u64;
        }
        shift_delete_register_slots(&mut regs);
        let stamps: Vec<u64> = regs.iter().map(|r| r.timestamp).collect();
        assert_eq!(stamps, vec![0, 9, 1, 2, 3, 4, 5, 6, 7, 8]);
    }
}
