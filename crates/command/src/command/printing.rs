//! Ex print/global/align/copy controllers keep cursor and message state in Rust.
use super::ranges::Exarg;
use crate::value::mbyte::Position;
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_state::typed_refs::{LiveBuffer, LiveBufferMut, LiveWindow, LiveWindowMut, buf, win};

#[inline(always)]
fn curwin_live<'a>() -> LiveWindow<'a> {
    crate::value::window::host::curwin_live().expect("curwin is non-null")
}

#[inline(always)]
fn curwin_live_mut<'a>() -> LiveWindowMut<'a> {
    crate::value::window::host::curwin_live_mut().expect("curwin is non-null")
}

#[inline(always)]
fn curbuf_live<'a>() -> LiveBuffer<'a> {
    crate::value::window::host::curbuf_live().expect("curbuf is non-null")
}

#[inline(always)]
fn curbuf_live_mut<'a>() -> LiveBufferMut<'a> {
    crate::value::window::host::curbuf_live_mut().expect("curbuf is non-null")
}

#[inline(always)]
fn current_cursor() -> Position {
    curwin_live().read(win::CURSOR)
}

#[inline(always)]
fn set_current_cursor(pos: Position) {
    curwin_live_mut().write(win::CURSOR, pos);
}

#[inline(always)]
fn set_cursor_line(line: i32) {
    let mut pos = current_cursor();
    pos.line = line;
    set_current_cursor(pos);
}

#[inline(always)]
fn set_cursor_line_col(line: i32, col: i32) {
    let mut pos = current_cursor();
    pos.line = line;
    pos.col = col;
    set_current_cursor(pos);
}

#[inline(always)]
fn is_single_window() -> bool {
    crate::value::window::host::firstwin_live().map(LiveWindow::as_ptr)
        == crate::value::window::host::lastwin_live().map(LiveWindow::as_ptr)
}

pub(crate) fn parse_c_i64(bytes: &[u8]) -> i64 {
    let mut i = 0;
    while matches!(
        bytes.get(i),
        Some(b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
    ) {
        i += 1;
    }
    let neg = match bytes.get(i) {
        Some(b'-') => {
            i += 1;
            true
        }
        Some(b'+') => {
            i += 1;
            false
        }
        _ => false,
    };
    let mut acc: i64 = 0;
    while let Some(&b) = bytes.get(i) {
        if !b.is_ascii_digit() {
            break;
        }
        let digit = i64::from(b - b'0');
        acc = if neg {
            acc.saturating_mul(10).saturating_sub(digit)
        } else {
            acc.saturating_mul(10).saturating_add(digit)
        };
        i += 1;
    }
    acc
}

fn format_line_number(out: &mut [u8], line: i32, width: usize) -> usize {
    if out.is_empty() {
        return 0;
    }
    let formatted = format!("{line:>width$} ");
    let n = formatted.len().min(out.len() - 1);
    out[..n].copy_from_slice(&formatted.as_bytes()[..n]);
    out[n] = 0;
    n
}

fn trimmed_line_bounds(line: &[u8]) -> (usize, usize, bool) {
    let start = line
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t'))
        .unwrap_or(line.len());
    let end = line[start..]
        .iter()
        .rposition(|&b| !matches!(b, b' ' | b'\t'))
        .map_or(start, |idx| start + idx + 1);
    let has_tab = line[start..end].contains(&b'\t');
    (start, end, has_tab)
}

fn should_report_sub_message(
    subs: i64,
    sub_lines: i64,
    report: i64,
    key_typed: bool,
    count_only: bool,
) -> bool {
    (subs > report && (key_typed || sub_lines > 1 || report < 1)) || count_only
}

fn format_sub_message(subs: i64, lines: i64, count_only: bool, interrupted: bool) -> String {
    let noun = if count_only {
        if subs == 1 { "match" } else { "matches" }
    } else if subs == 1 {
        "substitution"
    } else {
        "substitutions"
    };
    let line_word = if lines == 1 { "line" } else { "lines" };
    let prefix = if interrupted { "(Interrupted) " } else { "" };
    format!("{prefix}{subs} {noun} on {lines} {line_word}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AlignMode {
    Left,
    Right,
    Center,
}

impl AlignMode {
    fn from_cmdidx(cmdidx: i32, rightleft: bool) -> Self {
        if cmdidx == id(1) {
            if rightleft { Self::Right } else { Self::Left }
        } else if cmdidx == id(0) {
            if rightleft { Self::Left } else { Self::Right }
        } else {
            Self::Center
        }
    }

    fn into_cmdidx(self) -> i32 {
        match self {
            Self::Left => id(1),
            Self::Right => id(0),
            Self::Center => id(2),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AlignedLine {
    len: i32,
    has_tab: bool,
}

fn resolve_align_width(
    arg_width: i32,
    is_left: bool,
    textwidth: i64,
    wrapmargin: i64,
    win_width: i32,
) -> (i32, i32) {
    let mut width = arg_width;
    let mut indent = 0;
    if is_left {
        if width >= 0 {
            indent = width;
        }
    } else {
        if width <= 0 {
            width = textwidth as i32;
        }
        if width == 0 && wrapmargin > 0 {
            width = win_width - wrapmargin as i32;
        }
        if width <= 0 {
            width = 80;
        }
    }
    (width, indent)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CopyCursor {
    first: i32,
    last: i32,
    cur_line: i32,
    destination: i32,
}

impl CopyCursor {
    fn advance(&mut self) {
        if self.first == self.destination {
            self.first = self.cur_line;
        }
        self.first += 1;
        if self.cur_line < self.first {
            self.first += 1;
        }
        if self.cur_line < self.last {
            self.last += 1;
        }
        self.cur_line += 1;
    }
}

fn update_copy_op_marks(destination: i32, count: i32) {
    let mut buf = curbuf_live_mut();
    let mut start = buf.read(buf::OP_START);
    let mut end = buf.read(buf::OP_END);
    start.line = destination + 1;
    start.col = 0;
    end.line = destination + count;
    end.col = 0;
    buf.write(buf::OP_START, start);
    buf.write(buf::OP_END, end);
}

fn format_swapcommand(command: Option<&[u8]>, line: i32) -> Option<Vec<u8>> {
    match command {
        None if line <= 0 => None,
        None => {
            let mut buf = format!("{line}G").into_bytes();
            buf.push(0);
            Some(buf)
        }
        Some(cmd) => {
            let mut buf = Vec::with_capacity(cmd.len() + 3);
            buf.push(b':');
            buf.extend_from_slice(cmd);
            buf.push(b'\r');
            buf.push(0);
            Some(buf)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZKind {
    Back,
    Forward,
    CenterWithRules,
    PrevPage,
    Center,
    Default,
}

impl ZKind {
    const fn from_byte(b: u8) -> Self {
        match b {
            b'-' => Self::Back,
            b'+' => Self::Forward,
            b'=' => Self::CenterWithRules,
            b'^' => Self::PrevPage,
            b'.' => Self::Center,
            _ => Self::Default,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ZArgSpec {
    kind: ZKind,
    explicit_size: Option<i64>,
    distance: i32,
}

fn parse_z_arg(arg: &[u8]) -> Result<ZArgSpec, ()> {
    let first = arg.first().copied().unwrap_or(0);
    let kind = ZKind::from_byte(first);
    let mut p = usize::from(kind != ZKind::Default);
    while matches!(arg.get(p), Some(b'-' | b'+')) {
        p += 1;
    }
    let explicit_size = if p < arg.len() {
        if !arg[p].is_ascii_digit() {
            return Err(());
        }
        Some(parse_c_i64(&arg[p..]))
    } else {
        None
    };
    let distance = if matches!(kind, ZKind::Back | ZKind::Forward) {
        arg.iter().take_while(|&&b| b == first).count() as i32
    } else {
        p as i32
    };
    Ok(ZArgSpec {
        kind,
        explicit_size,
        distance,
    })
}

fn resolve_z_window_size(
    forceit: bool,
    rows: i32,
    single_window: bool,
    scroll: i64,
    view_height: i32,
) -> i64 {
    let size = if forceit {
        i64::from(rows) - 1
    } else if single_window {
        scroll * 2
    } else {
        i64::from(view_height) - 3
    };
    size.max(1)
}

fn clamp_z_explicit_size(explicit: i64, total_lines: i32, kind: ZKind) -> (i64, i64) {
    let cap = i64::from(2 * total_lines);
    let clamped = if explicit > cap || explicit < 0 {
        cap
    } else {
        explicit
    };
    let window_height = i64::from(clamped as i32);
    let display_size = if kind == ZKind::CenterWithRules {
        clamped + 2
    } else {
        clamped
    };
    (display_size, window_height)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ZRange {
    start: i32,
    end: i32,
    target: i32,
    separators: bool,
}

fn compute_z_range(
    line: i32,
    total_lines: i32,
    addr_count: i32,
    size: i32,
    kind: ZKind,
    distance: i32,
) -> ZRange {
    let (mut start, mut end, mut target, separators) = match kind {
        ZKind::Back => {
            let start = line - size * distance + 1;
            (start, start + size - 1, start + size - 1, false)
        }
        ZKind::CenterWithRules => (
            line - (size + 1) / 2 + 1,
            line + (size + 1) / 2 - 1,
            line,
            true,
        ),
        ZKind::PrevPage => (line - size * 2, line - size, line - size, false),
        ZKind::Center => {
            let end = line + (size + 1) / 2 - 1;
            (line - (size + 1) / 2 + 1, end, end, false)
        }
        ZKind::Forward | ZKind::Default => {
            let start = line
                + if kind == ZKind::Forward {
                    size * (distance - 1) + 1
                } else if addr_count == 0 {
                    1
                } else {
                    0
                };
            (start, start + size - 1, start + size - 1, false)
        }
    };
    start = start.max(1);
    end = end.min(total_lines);
    target = target.max(1).min(total_lines);
    ZRange {
        start,
        end,
        target,
        separators,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SortCompareMode {
    Locale,
    IgnoreCase,
    ExactBytes,
}

impl SortCompareMode {
    const fn select(locale: bool, ignore_case: bool) -> Self {
        if locale {
            Self::Locale
        } else if ignore_case {
            Self::IgnoreCase
        } else {
            Self::ExactBytes
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SubJoinFlag {
    List,
    Number,
    Print,
    None,
}

impl SubJoinFlag {
    fn from_cmd(cmd: &[u8]) -> Self {
        match cmd.first().copied() {
            Some(b'l') => Self::List,
            Some(b'#') => Self::Number,
            Some(b'p') => Self::Print,
            _ => Self::None,
        }
    }

    fn ex_flag(self) -> Option<i32> {
        match self {
            Self::List => Some(id(4)),
            Self::Number => Some(id(3)),
            Self::Print => Some(id(14)),
            Self::None => None,
        }
    }
}

fn is_sub_join_lines_candidate(pat: &[u8], sub: &[u8], cmd: &[u8]) -> bool {
    pat == b"\\n" && sub.is_empty() && (cmd.is_empty() || matches!(cmd, b"g" | b"l" | b"p" | b"#"))
}

fn id(i: usize) -> i32 {
    super::ex_cmds_retired::reovim_printing_ids[i]
}

/// Prints a buffer line with optional line-number prefix and `:list` formatting.
pub(crate) fn reovim_print_line_body(line: i32, number: bool, list: bool) {
    let win_ref = curwin_live();
    let show_number = number || win_ref.read(win::NUMBER) != 0;
    let win_ptr = win_ref.as_ptr();
    let mut text = [0u8; 30];
    // SAFETY: Current window and memline pointers are valid for the synchronous print callbacks.
    unsafe {
        if show_number {
            let width =
                crate::upcalls_l6_screen::reovim_upcall_l6s_number_width(win_ptr).max(0) as usize;
            format_line_number(&mut text, line, width);
            crate::message::reovim_msg_puts_hl(text.as_ptr(), id(7), false);
        }
        crate::message::reovim_msg_prt_line(crate::storage::memline::reovim_ml_get(line), list);
    }
}

/// Prints a buffer line for Ex commands unless filtered by `'messages'` / silent state.
pub(crate) fn reovim_print_line(line: i32, number: bool, list: bool, first: bool) {
    let saved = reovim_base::editor_globals::silent_mode();
    // SAFETY: Main-thread message globals and memline `line` storage are initialized.
    unsafe {
        if crate::message::reovim_message_filtered(crate::storage::memline::reovim_ml_get(line)) {
            return;
        }
        reovim_base::editor_globals::set_silent_mode(false);
        reovim_base::editor_globals::set_info_message(true);
        if (reovim_base::editor_globals::global_busy() == 0
            || *super::ex_cmds_retired::printing_native::need_kind())
            && first
        {
            crate::message::reovim_msg_start();
            crate::message::reovim_msg_ext_set_kind(c"list_cmd".as_ptr().cast());
            *super::ex_cmds_retired::printing_native::need_kind() = false;
        } else if !saved {
            crate::message::msg_putchar(i32::from(b'\n'));
        }
        reovim_print_line_body(line, number, list);
        if saved {
            crate::message::msg_putchar(i32::from(b'\n'));
            reovim_base::editor_globals::set_silent_mode(saved);
        }
        reovim_base::editor_globals::set_info_message(false);
    }
}

fn measure_cursor_line_width(scratch: &mut Vec<u8>) -> AlignedLine {
    // SAFETY: `get_cursor_line_ptr` returns a NUL-terminated buffer on the editor main thread.
    unsafe {
        let line = super::ex_cmds_retired::get_cursor_line_ptr();
        if line.is_null() {
            return AlignedLine {
                len: 0,
                has_tab: false,
            };
        }
        let bytes = CStr::from_ptr(line.cast()).to_bytes();
        if bytes.is_empty() {
            return AlignedLine {
                len: 0,
                has_tab: false,
            };
        }
        let (_start, end, has_tab) = trimmed_line_bounds(bytes);
        scratch.clear();
        scratch.extend_from_slice(&bytes[..end]);
        scratch.push(0);
        let len = super::ex_cmds_retired::reovim_linetabsize_str(scratch.as_mut_ptr());
        AlignedLine { len, has_tab }
    }
}

/// Emits substitute count/interrupt status message if reporting threshold or count-only applies.
pub(crate) extern "C-unwind" fn reovim_sub_message(count_only: bool) -> bool {
    let subs = i64::from(reovim_base::editor_globals::sub_nsubs());
    let lines = i64::from(reovim_base::editor_globals::sub_nlines());
    // SAFETY: Substitute counter globals and fixed-size message buffer are valid during synchronous message reporting.
    unsafe {
        let report = *super::ex_cmds_retired::printing_native::report();
        let key_typed = *super::ex_cmds_retired::printing_native::key_typed();
        let interrupted = *super::ex_cmds_retired::printing_native::interrupted();
        if should_report_sub_message(subs, lines, report, key_typed, count_only)
            && crate::message::reovim_messaging()
        {
            let formatted = format_sub_message(subs, lines, count_only, interrupted);
            let dst = core::slice::from_raw_parts_mut(
                super::ex_cmds_retired::printing_native::message_buffer(),
                super::ex_cmds_retired::MSG_BUF_LEN,
            );
            crate::message::copy_fixed_message(dst, formatted.as_bytes());
            if let Ok(msg) = CStr::from_bytes_until_nul(dst)
                && crate::message::msg_cstr(msg, 0)
            {
                crate::message::set_keep_msg_cstr(msg, 0);
            }
            return true;
        }
        if interrupted {
            let err = CStr::from_ptr((&raw const crate::startup::globals_retired::e_interr).cast());
            crate::message::emsg_cstr(err);
            return true;
        }
    }
    false
}

/// Executes `:left`, `:right`, or `:center` alignment over the `Exarg` line range.
pub(crate) fn reovim_ex_align(e: *mut Exarg) {
    let win_ref = curwin_live();
    let buf_ref = curbuf_live();
    let rightleft = win_ref.read(win::RIGHTLEFT) != 0;
    let saved = current_cursor();
    let textwidth = buf_ref.read(buf::TEXTWIDTH);
    let wrapmargin = buf_ref.read(buf::WRAPMARGIN);
    let view_width = win_ref.read(win::VIEW_WIDTH);
    let buf_ptr = buf_ref.as_ptr();

    // SAFETY: `e` and `(*e).arg` are valid NUL-terminated Exarg pointers; buffer/window globals remain live.
    unsafe {
        let ex = &mut *e;
        let mode = AlignMode::from_cmdidx(ex.cmdidx, rightleft);
        ex.cmdidx = mode.into_cmdidx();
        let arg_width = parse_c_i64(CStr::from_ptr(ex.arg.cast()).to_bytes()) as i32;
        let (width, indent) = resolve_align_width(
            arg_width,
            mode == AlignMode::Left,
            textwidth,
            wrapmargin,
            view_width,
        );
        if crate::storage::undo::reovim_undo_save_current(ex.line1 - 1, ex.line2 + 1) == 0 {
            return;
        }
        let mut scratch = Vec::new();
        for line in ex.line1..=ex.line2 {
            set_cursor_line(line);
            let new_indent = if mode == AlignMode::Left {
                indent
            } else {
                let measured = measure_cursor_line_width(&mut scratch);
                let len = measured.len - super::ex_cmds_retired::get_indent();
                if len <= 0 {
                    continue;
                }
                if mode == AlignMode::Center {
                    (width - len) / 2
                } else {
                    let mut right_indent = width - len;
                    if measured.has_tab {
                        while right_indent > 0 {
                            super::ex_cmds_retired::set_indent(right_indent, 0);
                            if measure_cursor_line_width(&mut scratch).len <= width {
                                loop {
                                    right_indent += 1;
                                    super::ex_cmds_retired::set_indent(right_indent, 0);
                                    if measure_cursor_line_width(&mut scratch).len > width {
                                        break;
                                    }
                                }
                                right_indent -= 1;
                                break;
                            }
                            right_indent -= 1;
                        }
                    }
                    right_indent
                }
            };
            super::ex_cmds_retired::set_indent(new_indent.max(0), 0);
        }
        crate::storage::change::views::changed_lines(
            buf_ptr,
            ex.line1,
            0,
            ex.line2 + 1,
            0,
            true,
        );
        set_current_cursor(saved);
        crate::command::ex_docmd_retired::beginline(id(6));
    }
}

/// Copies lines `first..=last` to `destination` in the current buffer.
pub(crate) fn reovim_ex_copy(first: i32, last: i32, destination: i32) {
    let count = last - first + 1;
    let buf_ptr = curbuf_live().as_ptr();
    // SAFETY: Main-thread `curbuf`/`curwin` and memline range `first..=last` are valid.
    unsafe {
        if *super::ex_cmds_retired::printing_native::modifier_flags() & id(5) == 0 {
            update_copy_op_marks(destination, count);
        }
        if crate::storage::undo::reovim_undo_save_current(destination, destination + 1) == 0 {
            return;
        }
        let mut cursor = CopyCursor {
            first,
            last,
            cur_line: destination,
            destination,
        };
        let mut scratch = Vec::new();
        while cursor.first <= cursor.last {
            set_cursor_line(cursor.cur_line);
            let line = crate::storage::memline::reovim_ml_get(cursor.first);
            let len = crate::storage::memline::reovim_ml_length(cursor.first).max(0) as usize;
            scratch.clear();
            if !line.is_null() && len > 0 {
                scratch.extend_from_slice(core::slice::from_raw_parts(line, len));
            }
            scratch.push(0);
            crate::storage::memline::reovim_ml_append_current(
                cursor.cur_line,
                scratch.as_mut_ptr(),
                0,
                0,
            );
            cursor.advance();
        }
        set_cursor_line(cursor.cur_line);
        crate::storage::change::reovim_change_line_marks(destination, count, false);
        if *super::ex_cmds_retired::printing_native::visual_active() {
            super::ex_cmds_retired::check_pos(
                buf_ptr,
                super::ex_cmds_retired::printing_native::visual(),
            );
        }
        crate::message::reovim_msgmore(count);
    }
}

/// # Safety
/// Marked-line iteration and command execution may mutate current buffer/window state.
pub(crate) unsafe extern "C-unwind" fn reovim_global_execute_one(cmd: *mut u8, line: i32) {
    set_cursor_line_col(line, 0);
    // SAFETY: `cmd` is a NUL-terminated Ex command string and `line` is valid in `curbuf`.
    unsafe {
        let cmd_bytes = CStr::from_ptr(cmd.cast()).to_bytes();
        let target = if cmd_bytes.is_empty() || cmd_bytes[0] == b'\n' {
            c"p".as_ptr().cast_mut().cast()
        } else {
            cmd
        };
        super::services::command(target, None, ptr::null_mut(), id(11));
    }
}

/// # Safety
/// Current buffer may change during global commands; line delta is reported only for the original buffer.
pub(crate) unsafe extern "C-unwind" fn reovim_global_execute(cmd: *mut u8) {
    let original = curbuf_live().as_ptr();
    reovim_base::editor_globals::set_msg_didout(true);
    reovim_base::editor_globals::set_sub_nsubs(0);
    reovim_base::editor_globals::set_sub_nlines(0);
    let old_count = super::ranges::lines();
    // SAFETY: `cmd` is a NUL-terminated Ex command string on the editor main thread.
    unsafe {
        crate::command::ex_docmd_retired::setpcmark();
        *super::ex_cmds_retired::printing_native::need_kind() = true;
        *super::ex_cmds_retired::printing_native::need_begin() = 0;
        reovim_base::editor_globals::set_global_busy(1);
        loop {
            // Native polling/command callbacks can mutate the shared interrupt flag.
            if *super::ex_cmds_retired::printing_native::interrupted() {
                break;
            }
            let line = crate::storage::memline::reovim_ml_first_marked();
            if line == 0 || reovim_base::editor_globals::global_busy() != 1 {
                break;
            }
            reovim_global_execute_one(cmd, line);
            crate::command::ex_docmd_retired::os_breakcheck();
        }
        reovim_base::editor_globals::set_global_busy(0);
        if *super::ex_cmds_retired::printing_native::need_begin() != 0 {
            crate::command::ex_docmd_retired::beginline(id(6));
        } else {
            super::ex_cmds_retired::check_cursor(curwin_live().as_ptr());
        }
        super::ex_cmds_retired::changed_line_abv_curs();
        if reovim_base::editor_globals::msg_col() == 0
            && *super::ex_cmds_retired::printing_native::scrolled() == 0
        {
            reovim_base::editor_globals::set_msg_didout(false);
        }
        if !reovim_sub_message(false) && curbuf_live().as_ptr() == original {
            crate::message::reovim_msgmore(super::ranges::lines() - old_count);
        }
    }
}

/// Ensures a preview window exists and enters or creates it as needed.
pub extern "C-unwind" fn reovim_tag_prepare_preview(undo: bool) -> bool {
    if curwin_live().read(win::PREVIEW) != 0 {
        return false;
    }
    let existing_preview = crate::value::window::host::windows_live_iter()
        .find(|w| w.read(win::PREVIEW) != 0)
        .map(LiveWindow::as_ptr);
    let size = reovim_base::editor_globals::g_do_tagpreview().max(0);
    // SAFETY: Main-thread window list and option globals are initialized.
    let created = unsafe {
        if let Some(target) = existing_preview {
            crate::command::ex_docmd_retired::win_enter(target, undo);
            false
        } else {
            super::help::retired::win_split(size, 0) != 0
        }
    };
    if !created {
        return false;
    }
    let mut cur = curwin_live_mut();
    cur.write(win::PREVIEW, 1);
    cur.write(win::FIXHEIGHT, 1);
    cur.write(win::SCROLLBIND, 0);
    cur.write(win::CURSORBIND, 0);
    cur.write(win::DIFF, 0);
    super::help::retired::reovim_help_native_set_option(id(8), c"0".as_ptr().cast(), 0, id(9));
    true
}

/// # Safety
/// Swap-command allocations and variable setter retain original borrowed lifetime contracts.
pub(crate) unsafe extern "C-unwind" fn reovim_set_swapcommand(command: *mut u8, line: i32) -> bool {
    // SAFETY: `command` is null or a NUL-terminated Ex command string on the editor main thread.
    unsafe {
        if *super::ex_cmds_retired::get_vim_var_str(id(10)) != 0 {
            return false;
        }
        let cmd_bytes = if command.is_null() {
            None
        } else {
            Some(CStr::from_ptr(command.cast()).to_bytes())
        };
        let Some(formatted) = format_swapcommand(cmd_bytes, line) else {
            return false;
        };
        crate::value::expression::evaluator::reovim_set_vim_var_string(
            id(10),
            formatted.as_ptr(),
            (formatted.len() - 1) as isize,
        );
        true
    }
}

/// Executes `:z` paging and updates cursor/window-height state.
pub(crate) fn reovim_ex_z(e: *mut Exarg) {
    let total_lines = super::ranges::lines();
    let win = curwin_live();
    let rows = crate::value::window::host::rows_val();
    let single_win = is_single_window();
    let scroll = win.read(win::SCROLL);
    let view_height = win.read(win::VIEW_HEIGHT);

    // SAFETY: `e` and `(*e).arg` are valid NUL-terminated Exarg pointers; `window_height` is initialized.
    let z_plan = unsafe {
        let ex = &*e;
        let arg_bytes = CStr::from_ptr(ex.arg.cast()).to_bytes();
        parse_z_arg(arg_bytes).map(|spec| {
            let base_size =
                resolve_z_window_size(ex.forceit != 0, rows, single_win, scroll, view_height);
            let size = if let Some(explicit) = spec.explicit_size {
                let (display_size, win_height) =
                    clamp_z_explicit_size(explicit, total_lines, spec.kind);
                *super::ex_cmds_retired::printing_native::window_height() = win_height;
                display_size
            } else {
                base_size
            };
            let range = compute_z_range(
                ex.line2,
                total_lines,
                ex.addr_count,
                size as i32,
                spec.kind,
                spec.distance,
            );
            (ex.line2, ex.flags, range)
        })
    };

    let Ok((line, flags, range)) = z_plan else {
        crate::message::emsg_cstr(c"E144: Non-numeric argument to :z");
        return;
    };
    for n in range.start..=range.end {
        if range.separators && n == line {
            separator();
        }
        reovim_print_line(n, flags & id(3) != 0, flags & id(4) != 0, n == range.start);
        if range.separators && n == line {
            separator();
        }
    }
    if current_cursor().line != range.target {
        set_cursor_line_col(range.target, 0);
    }
    reovim_base::editor_globals::set_ex_no_reprint(true);
}

fn separator() {
    let columns = crate::value::window::host::columns_val();
    // SAFETY: Main-thread message output is initialized.
    unsafe {
        crate::message::msg_putchar(i32::from(b'\n'));
        for _ in 1..columns {
            crate::message::msg_putchar(i32::from(b'-'));
        }
    }
}

/// Compare two byte slices in exact unsigned byte order (`strcmp`), returning `-1`, `0`, or `1`.
pub(crate) fn compare_sort_bytes(a: &[u8], b: &[u8]) -> i32 {
    match a.cmp(b) {
        core::cmp::Ordering::Less => -1,
        core::cmp::Ordering::Equal => 0,
        core::cmp::Ordering::Greater => 1,
    }
}

/// # Safety
/// Strings are terminated; locale and case globals are consulted for every comparison.
pub(crate) unsafe extern "C-unwind" fn reovim_sort_string_compare(
    a: *const c_void,
    b: *const c_void,
) -> i32 {
    // SAFETY: `a` and `b` are valid NUL-terminated C strings and sort globals are initialized.
    unsafe {
        use crate::ffi::libc_ext::{strcasecmp, strcoll};
        let mode = SortCompareMode::select(
            *super::ex_cmds_retired::printing_native::locale_sort(),
            *super::ex_cmds_retired::printing_native::ignore_case_sort(),
        );
        match mode {
            SortCompareMode::Locale => strcoll(a.cast(), b.cast()),
            // Preserve Neovim's STRICMP (`strcasecmp`) semantics, which follow LC_CTYPE
            // byte-wise `tolower` under UTF-8 locales such as `en_US.UTF-8`.
            SortCompareMode::IgnoreCase => strcasecmp(a.cast(), b.cast()),
            SortCompareMode::ExactBytes => {
                let a_bytes = CStr::from_ptr(a.cast()).to_bytes();
                let b_bytes = CStr::from_ptr(b.cast()).to_bytes();
                compare_sort_bytes(a_bytes, b_bytes)
            }
        }
    }
}

/// Executes `:change` by deleting the target range and entering Ex append.
pub(crate) fn reovim_ex_change(e: *mut Exarg) {
    let buf_ref = curbuf_live();
    let auto = buf_ref.read(buf::AUTOINDENT) != 0;
    let win_ptr = curwin_live().as_ptr();
    // SAFETY: `e` is a valid main-thread `Exarg` pointer for `:change`.
    unsafe {
        let ex = &mut *e;
        if ex.line2 >= ex.line1
            && crate::storage::undo::reovim_undo_save_current(ex.line1 - 1, ex.line2 + 1) == 0
        {
            return;
        }
        if if ex.forceit != 0 { !auto } else { auto } {
            *super::ex_cmds_retired::printing_native::append_indent() =
                super::ex_cmds_retired::get_indent_lnum(ex.line1);
        }
        let mut line = ex.line2;
        while line >= ex.line1 {
            if buf_ref.read(buf::MLFLAGS) & id(15) != 0 {
                break;
            }
            crate::storage::memline::reovim_ml_delete_current(ex.line1, 0);
            line -= 1;
        }
        super::ex_cmds_retired::check_cursor_lnum(win_ptr);
        crate::storage::change::reovim_change_line_marks(ex.line1, ex.line2 - line, true);
        ex.line2 = ex.line1;
        super::ex_cmds_retired::retired_ex_append(e);
    }
}

/// # Safety
/// Pattern, replacement and command are terminated strings; Native services borrow them synchronously.
pub(crate) unsafe extern "C-unwind" fn reovim_sub_join_lines(
    e: *mut Exarg,
    pat: *mut u8,
    len: usize,
    sub: *const u8,
    cmd: *const u8,
    save: bool,
    keep: bool,
) -> bool {
    if pat.is_null() {
        return false;
    }
    // SAFETY: `e` is valid; `pat`, `sub`, and `cmd` are NUL-terminated strings.
    unsafe {
        let pat_bytes = CStr::from_ptr(pat.cast()).to_bytes();
        let sub_bytes = CStr::from_ptr(sub.cast()).to_bytes();
        let cmd_bytes = CStr::from_ptr(cmd.cast()).to_bytes();
        if !is_sub_join_lines_candidate(pat_bytes, sub_bytes, cmd_bytes) {
            return false;
        }
        let ex = &mut *e;
        if ex.skip != 0 {
            return true;
        }
        set_cursor_line(ex.line1);
        if let Some(flag) = SubJoinFlag::from_cmd(cmd_bytes).ex_flag() {
            ex.flags = flag;
        }
        let count = ex.line2 - ex.line1 + 1 + i32::from(ex.line2 < super::ranges::lines());
        if count > 1 {
            crate::command::ex_docmd_retired::do_join(count as usize, false, true, false, true);
            reovim_base::editor_globals::set_sub_nsubs(count - 1);
            reovim_base::editor_globals::set_sub_nlines(1);
            reovim_sub_message(false);
            super::operations::reovim_ex_may_print(e);
        }
        if save {
            if !keep {
                super::ex_cmds_retired::save_re_pat(
                    id(12),
                    pat,
                    len,
                    i32::from(crate::options::magic_isset()),
                );
            }
            super::ex_cmds_retired::add_to_history(id(13), pat, len, true, 0);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_c_i64_handles_whitespace_signs_trailing_and_saturation() {
        assert_eq!(parse_c_i64(b"42"), 42);
        assert_eq!(parse_c_i64(b"  \t+123abc"), 123);
        assert_eq!(parse_c_i64(b"\n-99xyz"), -99);
        assert_eq!(parse_c_i64(b""), 0);
        assert_eq!(parse_c_i64(b"abc"), 0);
        assert_eq!(parse_c_i64(b"99999999999999999999999"), i64::MAX);
        assert_eq!(parse_c_i64(b"-99999999999999999999999"), i64::MIN);
    }

    #[test]
    fn format_line_number_pads_and_truncates_safely() {
        let mut buf = [0xAAu8; 16];
        let n = format_line_number(&mut buf, 7, 4);
        assert_eq!(&buf[..n], b"   7 ");
        assert_eq!(buf[n], 0);

        let mut small = [0xAAu8; 4];
        let n = format_line_number(&mut small, 12345, 5);
        assert_eq!(n, 3);
        assert_eq!(&small, b"123\0");

        let mut empty = [];
        assert_eq!(format_line_number(&mut empty, 1, 2), 0);
    }

    #[test]
    fn trimmed_line_bounds_strips_outer_whitespace_and_detects_inner_tabs() {
        assert_eq!(trimmed_line_bounds(b"  \thello\tworld \t "), (3, 14, true));
        assert_eq!(trimmed_line_bounds(b"\t  hello world  \t"), (3, 14, false));
        assert_eq!(trimmed_line_bounds(b"   \t  "), (6, 6, false));
        assert_eq!(trimmed_line_bounds(b""), (0, 0, false));
    }

    #[test]
    fn sub_message_predicate_and_formatting_handle_plurals_and_interrupts() {
        assert!(should_report_sub_message(3, 1, 2, true, false));
        assert!(!should_report_sub_message(2, 1, 2, true, false));
        assert!(!should_report_sub_message(3, 1, 2, false, false));
        assert!(should_report_sub_message(3, 2, 2, false, false));
        assert!(should_report_sub_message(0, 0, 5, false, true));

        assert_eq!(
            format_sub_message(1, 1, false, false),
            "1 substitution on 1 line"
        );
        assert_eq!(
            format_sub_message(4, 2, false, true),
            "(Interrupted) 4 substitutions on 2 lines"
        );
        assert_eq!(format_sub_message(1, 3, true, false), "1 match on 3 lines");
        assert_eq!(format_sub_message(2, 1, true, false), "2 matches on 1 line");
    }

    #[test]
    fn resolve_align_width_and_mode_handle_rightleft_and_defaults() {
        assert_eq!(AlignMode::from_cmdidx(id(1), false), AlignMode::Left);
        assert_eq!(AlignMode::from_cmdidx(id(1), true), AlignMode::Right);
        assert_eq!(AlignMode::from_cmdidx(id(0), false), AlignMode::Right);
        assert_eq!(AlignMode::from_cmdidx(id(0), true), AlignMode::Left);
        assert_eq!(AlignMode::from_cmdidx(id(2), true), AlignMode::Center);

        assert_eq!(resolve_align_width(4, true, 72, 0, 100), (4, 4));
        assert_eq!(resolve_align_width(-3, true, 72, 0, 100), (-3, 0));
        assert_eq!(resolve_align_width(0, false, 72, 10, 100), (72, 0));
        assert_eq!(resolve_align_width(0, false, 0, 10, 100), (90, 0));
        assert_eq!(resolve_align_width(0, false, 0, 0, 100), (80, 0));
        assert_eq!(resolve_align_width(60, false, 72, 10, 100), (60, 0));
    }

    #[test]
    fn copy_cursor_advances_across_overlap_cases() {
        let mut after = CopyCursor {
            first: 2,
            last: 3,
            cur_line: 5,
            destination: 5,
        };
        after.advance();
        assert_eq!(after.first, 3);
        assert_eq!(after.last, 3);
        assert_eq!(after.cur_line, 6);

        let mut before = CopyCursor {
            first: 5,
            last: 6,
            cur_line: 2,
            destination: 2,
        };
        before.advance();
        assert_eq!(before.first, 7);
        assert_eq!(before.last, 7);
        assert_eq!(before.cur_line, 3);

        let mut inside = CopyCursor {
            first: 3,
            last: 5,
            cur_line: 3,
            destination: 3,
        };
        inside.advance();
        assert_eq!(inside.first, 4);
        assert_eq!(inside.last, 6);
        assert_eq!(inside.cur_line, 4);
    }

    #[test]
    fn format_swapcommand_formats_line_and_command_cases() {
        assert_eq!(format_swapcommand(None, 0), None);
        assert_eq!(format_swapcommand(None, -2), None);
        assert_eq!(format_swapcommand(None, 42), Some(b"42G\0".to_vec()));
        assert_eq!(
            format_swapcommand(Some(b"set ft=rust"), 0),
            Some(b":set ft=rust\r\0".to_vec())
        );
    }

    #[test]
    fn parse_z_arg_and_compute_z_range_cover_all_kinds() {
        assert_eq!(
            parse_z_arg(b"---10"),
            Ok(ZArgSpec {
                kind: ZKind::Back,
                explicit_size: Some(10),
                distance: 3,
            })
        );
        assert_eq!(
            parse_z_arg(b"=5"),
            Ok(ZArgSpec {
                kind: ZKind::CenterWithRules,
                explicit_size: Some(5),
                distance: 1,
            })
        );
        assert_eq!(parse_z_arg(b"+abc"), Err(()));

        assert_eq!(
            resolve_z_window_size(true, 40, true, 12, 30),
            39
        );
        assert_eq!(
            resolve_z_window_size(false, 40, true, 12, 30),
            24
        );
        assert_eq!(
            resolve_z_window_size(false, 40, false, 12, 2),
            1
        );
        assert_eq!(
            clamp_z_explicit_size(5, 10, ZKind::CenterWithRules),
            (7, 5)
        );
        assert_eq!(
            clamp_z_explicit_size(99, 10, ZKind::Default),
            (20, 20)
        );

        assert_eq!(
            compute_z_range(20, 100, 1, 10, ZKind::CenterWithRules, 1),
            ZRange {
                start: 16,
                end: 24,
                target: 20,
                separators: true,
            }
        );
        assert_eq!(
            compute_z_range(10, 15, 0, 10, ZKind::Default, 0),
            ZRange {
                start: 11,
                end: 15,
                target: 15,
                separators: false,
            }
        );
        assert_eq!(
            compute_z_range(25, 100, 1, 10, ZKind::PrevPage, 1),
            ZRange {
                start: 5,
                end: 15,
                target: 15,
                separators: false,
            }
        );
    }

    #[test]
    fn sub_join_flag_and_candidate_match_valid_flags() {
        assert_eq!(SubJoinFlag::from_cmd(b"l").ex_flag(), Some(id(4)));
        assert_eq!(SubJoinFlag::from_cmd(b"#").ex_flag(), Some(id(3)));
        assert_eq!(SubJoinFlag::from_cmd(b"p").ex_flag(), Some(id(14)));
        assert_eq!(SubJoinFlag::from_cmd(b"").ex_flag(), None);

        assert!(is_sub_join_lines_candidate(b"\\n", b"", b""));
        assert!(is_sub_join_lines_candidate(b"\\n", b"", b"g"));
        assert!(is_sub_join_lines_candidate(b"\\n", b"", b"#"));
        assert!(!is_sub_join_lines_candidate(b"\\n", b"x", b"g"));
        assert!(!is_sub_join_lines_candidate(b"\\t", b"", b"g"));
        assert!(!is_sub_join_lines_candidate(b"\\n", b"", b"gl"));
        assert!(!is_sub_join_lines_candidate(b"\\n", b"", b"c"));
    }

    #[test]
    fn sort_compare_mode_and_bytes_handle_exact_unsigned_order() {
        assert_eq!(SortCompareMode::select(true, true), SortCompareMode::Locale);
        assert_eq!(
            SortCompareMode::select(false, true),
            SortCompareMode::IgnoreCase
        );
        assert_eq!(
            SortCompareMode::select(false, false),
            SortCompareMode::ExactBytes
        );
        assert_eq!(compare_sort_bytes(b"abc", b"abc"), 0);
        assert_eq!(compare_sort_bytes(b"abc", b"abd"), -1);
        assert_eq!(compare_sort_bytes(b"abd", b"abc"), 1);
        assert_eq!(compare_sort_bytes(b"Abc", b"abc"), -1);
        assert_eq!(compare_sort_bytes(b"a", b"ab"), -1);
    }
}
