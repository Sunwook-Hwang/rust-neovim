//! Register operations own allocation and dispatch, borrowing buffer and hook state.
use super::{BlockDefinition, YankRegister};
use crate::input::complete::{
    VEventGuard,
    host::{DictField, dict_set, dict_set_readonly},
};
use crate::value::List;
use crate::{
    input::buffer::OperatorArguments,
    storage::memline,
    value::{self, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
use reovim_base::{
    registers::{self, Slot},
    yank_register::RegisterLine,
};
use reovim_state::typed_refs::buf;
#[inline]
pub(crate) fn block_prepare(
    oap: &mut OperatorArguments,
    bdp: &mut BlockDefinition,
    lnum: i32,
    is_del: bool,
) {
    // SAFETY: `oap` and `bdp` are valid mutable references; editor state is live on the main thread.
    unsafe {
        crate::value::operators::reovim_block_prep(
            (oap as *mut OperatorArguments).cast(),
            (bdp as *mut BlockDefinition).cast(),
            lnum,
            is_del,
        )
    }
}
#[inline]
pub(crate) fn character_prepare(
    start: Position,
    end: Position,
    bdp: &mut BlockDefinition,
    lnum: i32,
    inclusive: bool,
) {
    // SAFETY: `bdp` is a valid mutable reference; editor state is live on the main thread.
    unsafe {
        crate::value::operators::reovim_charwise_block_prep(
            start,
            end,
            (bdp as *mut BlockDefinition).cast(),
            lnum,
            inclusive,
        )
    }
}
#[inline]
pub(crate) fn has_event() -> bool {
    crate::autocmd::dispatch::reovim_autocmd_has_event(super::retired::RECORDING_EVENTS[2])
}
pub(crate) use crate::value::operators::reovim_get_op_char as operation_character;
fn autocommands() {
    crate::input::os::os_hf::apply_event(super::retired::RECORDING_EVENTS[2]);
}
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen as update_screen;
#[inline]
pub(crate) fn yank_message(lines: usize, motion: i32, name: i32) {
    use crate::message::{FormatArg, format_message, smsg_fmt};
    let suffix = if name == 0 {
        Vec::new()
    } else {
        format_message(c" into \"%c", &[FormatArg::Signed(i64::from(name))])
    };
    let offset = if motion == 2 { 0 } else { 2 };
    let format = super::retired::reovim_register_plural(
        super::retired::YANK_FORMATS[offset],
        super::retired::YANK_FORMATS[offset + 1],
        lines,
    );
    smsg_fmt(
        0,
        format,
        &[FormatArg::Signed(lines as i64), FormatArg::Bytes(&suffix)],
    );
}
pub(crate) use crate::message::reovim_msg_ext_set_kind as message_kind;
#[inline]
pub(crate) fn title() {
    crate::message::msg_puts_title_bytes(b"\nType Name Content")
}
pub(crate) use crate::message::filtered_cstr as filter;
pub(crate) use crate::message::msg_puts_bytes as put_string;
pub(crate) use crate::message::msg_puts_hl_bytes as put_highlight;
pub(crate) use crate::message::reovim_msg_putchar as put_character;
#[inline]
pub(crate) fn alternate_name(name: &mut *mut u8) -> bool {
    // SAFETY: `name` is a valid mutable pointer slot; buffer list is live on the main thread.
    unsafe {
        let mut line = 0;
        crate::value::window::reovim_buflist_name_nr(0, name, &mut line) != 0
    }
}
fn current_buffer() -> *mut u8 {
    crate::cursor::curbuf().as_ptr().cast::<u8>()
}
fn contains(s: &[u8], ch: u8) -> bool {
    s.contains(&ch)
}

/// Pure Safe Rust core of `format_reg_type`: writes `"V"`, `"v"`, `"\x16<width+1>"`, or `""`
/// NUL-terminated into `out` without allocation, returning the written byte length excluding NUL.
pub(super) fn format_reg_type_into(motion: i32, width: i32, out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    match motion {
        1 => {
            if out.len() > 1 {
                out[0] = b'V';
                out[1] = 0;
                1
            } else {
                out[0] = 0;
                0
            }
        }
        0 => {
            if out.len() > 1 {
                out[0] = b'v';
                out[1] = 0;
                1
            } else {
                out[0] = 0;
                0
            }
        }
        2 => {
            let number = width.wrapping_add(1);
            let negative = number < 0;
            let mut remaining = number.unsigned_abs();
            let mut digits = [0u8; 10];
            let mut used = 0;
            loop {
                digits[used] = b'0' + (remaining % 10) as u8;
                used += 1;
                remaining /= 10;
                if remaining == 0 {
                    break;
                }
            }
            let mut index = 0;
            for byte in core::iter::once(22)
                .chain(negative.then_some(b'-'))
                .chain(digits[..used].iter().rev().copied())
            {
                if index + 1 < out.len() {
                    out[index] = byte;
                    index += 1;
                }
            }
            out[index] = 0;
            index
        }
        _ => {
            out[0] = 0;
            0
        }
    }
}

/// Pure Safe Rust check for promoting an exclusive multi-line charwise yank starting and ending at
/// column 0 into a linewise yank (matching `op_yank_reg` in `register.c`).
fn should_promote_yank_to_linewise(
    motion: i32,
    start_col: i32,
    end_col: i32,
    inclusive: bool,
    visual: bool,
    sel_is_old: bool,
    line_count: usize,
) -> bool {
    motion == 0
        && start_col == 0
        && !inclusive
        && (!visual || sel_is_old)
        && end_col == 0
        && line_count > 1
}

/// Pure Safe Rust NUL-terminated concatenation of `prefix` and `suffix` into `out`
/// (which must have length `>= prefix.len() + suffix.len() + 1`).
fn concat_cstr_bytes_into(out: &mut [u8], prefix: &[u8], suffix: &[u8]) {
    let p_len = prefix.len();
    out[..p_len].copy_from_slice(prefix);
    out[p_len..p_len + suffix.len()].copy_from_slice(suffix);
    out[p_len + suffix.len()] = 0;
}

const EMPTY_BLOCK_DEF: BlockDefinition = BlockDefinition {
    start_spaces: 0,
    end_spaces: 0,
    text_length: 0,
    text: ptr::null_mut(),
    remaining_fields: [0; 10],
};

/// The text of the operator as a new register.
fn yanked_text(o: &mut OperatorArguments) -> YankRegister {
    let mut motion = o.motion;
    let mut last = o.end.line;
    let sel_is_old = reovim_base::option_values::SELECTION.first_byte() == b'o';
    if should_promote_yank_to_linewise(
        o.motion,
        o.start.col,
        o.end.col,
        o.inclusive,
        o.visual,
        sel_is_old,
        o.line_count as usize,
    ) {
        motion = 1;
        last -= 1;
    }
    let mut width = 0;
    if motion == 2 {
        width = o.end_column - o.start_column;
        if reovim_base::window_cursor::current().curswant() == i32::MAX && width > 0 {
            width -= 1;
        }
    }
    let mut block = EMPTY_BLOCK_DEF;
    let time = crate::os_time::entry_os_time();
    let lines = (o.start.line..last + 1).map(|line| match motion {
        2 => {
            block_prepare(o, &mut block, line, false);
            block_text(&block, o.exclude_whitespace)
        }
        1 => {
            let size = memline::reovim_ml_length(line) as usize;
            let text = memline::reovim_ml_get(line);
            // SAFETY: the line has `size` bytes, which are copied before the next line is read.
            RegisterLine::new(unsafe { core::slice::from_raw_parts(text, size) })
        }
        0 => {
            character_prepare(o.start, o.end, &mut block, line, o.inclusive);
            // SAFETY: the text lies in the line that is read now, which ends with a NUL.
            let text = unsafe { CStr::from_ptr(block.text.cast()) }.to_bytes();
            let text = &text[..text.len().min(block.text_length as usize)];
            let (start, end) = (block.start_spaces as usize, block.end_spaces as usize);
            super::yanked_line(text, start, end, false)
        }
        _ => std::process::abort(),
    });
    YankRegister::new(motion, width, time, lines)
}

/// The part of a line that `block` covers.
fn block_text(block: &BlockDefinition, exclude_whitespace: bool) -> RegisterLine {
    let length = block.text_length as usize;
    let text = if length == 0 {
        &[][..]
    } else {
        // SAFETY: the block was just prepared: its text lies in the line that is read now.
        unsafe { core::slice::from_raw_parts(block.text, length) }
    };
    super::yanked_line(
        text,
        block.start_spaces as usize,
        block.end_spaces as usize,
        exclude_whitespace,
    )
}

/// Adds a yank to a register that is set: lines make it linewise, and characters go on in its last
/// line unless 'cpoptions' has ">".
fn append_yanked(target: &mut YankRegister, mut lines: Vec<RegisterLine>, motion: i32) {
    if motion == 1 {
        target.motion = 1;
    }
    if target.motion == 0
        && !lines.is_empty()
        && !contains(
            reovim_base::option_values::CPOPTIONS.read().to_bytes(),
            b'>',
        )
        && let Some(last) = target.lines_mut().last_mut()
    {
        last.push(lines.remove(0).as_bytes());
    }
    target.append_lines(lines);
}

/// Yanks the text of the operator into the register `slot`, or adds it there.
pub fn op_yank_reg(o: &mut OperatorArguments, message: bool, slot: Slot, append: bool) {
    let append = append && registers::get(slot).is_set();
    if !append {
        // The old text goes first: both are never there together.
        registers::clear(slot);
    }
    let mut yanked = yanked_text(o);
    let (motion, line_count) = (yanked.motion, yanked.lines().len());
    if append {
        let lines = yanked.take_lines();
        registers::change(slot, |target| append_yanked(target, lines, motion));
    } else {
        registers::set(slot, yanked);
    }
    finish_yank(o, message, motion, line_count);
}

/// `op_yank_reg` for a register of C code.
pub(super) fn op_yank_into(
    o: &mut OperatorArguments,
    message: bool,
    target: &mut YankRegister,
    append: bool,
) {
    let mut yanked = yanked_text(o);
    let (motion, line_count) = (yanked.motion, yanked.lines().len());
    if append && target.is_set() {
        append_yanked(target, yanked.take_lines(), motion);
    } else {
        *target = yanked;
    }
    finish_yank(o, message, motion, line_count);
}

/// Says how much was yanked and sets the marks '[ and '].
fn finish_yank(o: &OperatorArguments, message: bool, motion: i32, line_count: usize) {
    if message {
        let reported = if motion == 0 && line_count == 1 {
            0
        } else {
            line_count
        };
        if reported > reovim_base::option_values::REPORT.get() as usize {
            // SAFETY: the current window is live.
            unsafe { update_top(reovim_base::live_state::current_window_ptr()) };
            if reovim_base::editor_globals::must_redraw() != 0 {
                update_screen();
            }
            yank_message(reported, motion, o.register);
        }
    }
    if crate::startup::globals_retired::cmdmod.int(0) & 0x800 == 0 {
        let (mut start, mut end) = (o.start, o.end);
        if motion == 1 {
            start.col = 0;
            end.col = i32::MAX;
        } else if !o.inclusive {
            memline::reovim_ml_decrement_skip(&mut end);
        }
        let mut buffer = value::window::host::curbuf_live_mut().expect("live curbuf");
        buffer.write(buf::OP_START, start);
        buffer.write(buf::OP_END, end);
    }
}

/// The lines of `register` as a new list.
pub(crate) fn list_of_lines(register: &YankRegister) -> &'static mut List {
    let lines = register.lines();
    let Some(list) = List::alloc_new(lines.len() as isize) else {
        std::process::abort();
    };
    for line in lines {
        list.append_bytes(line.as_bytes());
    }
    list
}

/// Runs the `TextYankPost` autocommands for `register`, which they may write.
pub fn do_autocmd_textyankpost(o: &OperatorArguments, register: &YankRegister) {
    if !has_event() {
        return;
    }
    let Some(_yank_guard) = super::YankPostGuard::try_enter() else {
        return;
    };
    let list = list_of_lines(register);
    list.lock = 2;
    let mut kind = [0u8; 34];
    let _ = format_reg_type_into(register.motion, register.width, &mut kind);
    let kind = &kind[..memchr::memchr(0, &kind).unwrap_or(kind.len())];
    // The character, or nothing for 0.
    let (name, operator) = (o.register as u8, operation_character(o.operation) as u8);
    let (name, operator) = ([name], [operator]);
    let guard = VEventGuard::enter();
    let set = |key, field| dict_set(guard.event, key, field);
    set(c"regcontents", DictField::List(list));
    set(c"regtype", DictField::Bytes(kind));
    set(
        c"regname",
        DictField::Bytes(&name[..usize::from(name[0] != 0)]),
    );
    set(c"inclusive", DictField::Bool(o.inclusive));
    set(
        c"operator",
        DictField::Bytes(&operator[..usize::from(operator[0] != 0)]),
    );
    set(c"visual", DictField::Bool(o.visual));
    dict_set_readonly(guard.event);
    let _lock = reovim_base::live_state::TextLock::enter();
    autocommands();
}

/// # Safety
/// Ex argument and message/register state obey Native listing and filtering contracts.
pub unsafe fn reovim_ex_display(ex: *mut c_void) {
    unsafe {
        let mut argument = *(ex
            .cast::<u8>()
            .add(crate::input::EX_ARGUMENT)
            .cast::<*mut u8>());
        if !argument.is_null() && *argument == 0 {
            argument = ptr::null_mut();
        }
        message_kind(reovim_base::message_kind::MessageKind::ListCmd);
        reovim_base::editor_globals::set_msg_ext_skip_flush(true);
        title();
        for index in 0..=Slot::COUNT {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let slot = index.checked_sub(1).and_then(Slot::at);
            let name = i32::from(super::name(slot));
            if !argument.is_null()
                && !contains(CStr::from_ptr(argument.cast()).to_bytes(), name as u8)
            {
                continue;
            }
            let kind = match super::register_type(name) {
                Some((1, _)) => b'l',
                Some((0, _)) => b'c',
                _ => b'b',
            };
            let previous = registers::previous();
            let mut shown = slot.or(previous).unwrap_or(Slot::YANKED);
            if let Some((provided, _)) = super::super::clipboard::clipboard_get(name, true) {
                shown = provided;
            }
            if name == value::mbyte::reovim_mb_tolower(reovim_base::editor_globals::redir_reg())
                || (reovim_base::editor_globals::redir_reg() == 34 && Some(shown) == previous)
            {
                continue;
            }
            let register = registers::get(shown);
            if register.is_set() {
                let lines = register.lines();
                let show = lines.is_empty() || lines.iter().any(|line| !filter(line.as_c_str()));
                if show {
                    put_character(10);
                    put_string(b"  ");
                    put_character(kind as i32);
                    put_string(b"  \"");
                    put_character(name);
                    put_string(b"   ");
                    let mut room = crate::value::window::host::columns_val() - 11;
                    for (index, line) in lines.iter().enumerate() {
                        if room <= 1 {
                            break;
                        }
                        if index != 0 {
                            put_highlight(b"^J", crate::input::register::retired::HLF_8, false);
                            room -= 2;
                        }
                        show_clusters(line.as_c_str().to_bytes(), &mut room);
                    }
                    if room > 1 && register.motion == 1 {
                        put_highlight(b"^J", crate::input::register::retired::HLF_8, false);
                    }
                }
                super::super::os::reovim_os_breakcheck();
            }
        }
        let insert = super::super::edit::reovim_get_last_insert();
        let last_cmdline = reovim_base::editor_globals::LAST_CMDLINE.get();
        let text_of = |text: *mut u8| (!text.is_null()).then(|| CStr::from_ptr(text.cast()));
        for index in 0..3 {
            let (name, text, skip, prefix) = match index {
                0 => (b'.', text_of(insert.data), true, &b"\n  c  \".   "[..]),
                1 => (b':', last_cmdline.as_deref(), false, &b"\n  c  \":   "[..]),
                _ => (
                    b'%',
                    text_of(
                        *current_buffer()
                            .add(super::FILENAME_OFFSET)
                            .cast::<*mut u8>(),
                    ),
                    false,
                    &b"\n  c  \"%   "[..],
                ),
            };
            if let Some(text) = text
                && (argument.is_null()
                    || contains(CStr::from_ptr(argument.cast()).to_bytes(), name))
                && !reovim_base::editor_globals::got_int()
                && !filter(text)
            {
                put_string(prefix);
                show_text(text, skip);
            }
        }
        // Preserve the Native '%' filter for the alternate-name row.
        if (argument.is_null() || contains(CStr::from_ptr(argument.cast()).to_bytes(), b'%'))
            && !reovim_base::editor_globals::got_int()
        {
            let mut name = ptr::null_mut();
            if alternate_name(&mut name)
                && let Some(name) = text_of(name)
                && !filter(name)
            {
                put_string(b"\n  c  \"#   ");
                show_text(name, false);
            }
        }
        if let Some(search) = crate::search::patterns::state::last_used_pattern()
            && let search = search.as_cstr()
            && (argument.is_null() || contains(CStr::from_ptr(argument.cast()).to_bytes(), b'/'))
            && !reovim_base::editor_globals::got_int()
            && !filter(search)
        {
            put_string(b"\n  c  \"/   ");
            show_text(search, false);
        }
        super::with_expr_line_cstr(|expr| {
            if let Some(expression) = expr
                && (argument.is_null()
                    || contains(CStr::from_ptr(argument.cast()).to_bytes(), b'='))
                && !reovim_base::editor_globals::got_int()
                && !filter(expression)
            {
                put_string(b"\n  c  \"=   ");
                show_text(expression, false);
            }
        });
        reovim_base::editor_globals::set_msg_ext_skip_flush(false);
    }
}

pub(crate) use crate::cursor::viewport::scroll::reovim_update_topline as update_top;

/// Shows the characters of `line` that fit into `room` cells.
fn show_clusters(line: &[u8], room: &mut i32) {
    let arabic = value::mbyte::arabic_shaping();
    emit_reg_display_line(
        line,
        room,
        crate::cursor::ptr2cells_slice,
        |rest| crate::cursor::cluster_len_in_cstr(rest, 0, arabic),
        |chunk| {
            crate::message::msg_outtrans_bytes(chunk, 0, false);
        },
    );
}

/// Shows the text of a read-only register, cut at the screen width (`dis_msg()`); with
/// `skip_escape` without the ESC that ended an insert.
fn show_text(text: &CStr, skip_escape: bool) {
    let bytes = text.to_bytes();
    let bytes = match bytes.strip_suffix(b"\x1b") {
        Some(rest) if skip_escape => rest,
        _ => bytes,
    };
    let mut room = crate::value::window::host::columns_val() - 6;
    show_clusters(bytes, &mut room);
    super::super::os::reovim_os_breakcheck();
}

/// Pure Safe Rust stepper for `:display` register line output: emits character clusters while
/// display `room` remains non-negative.
fn emit_reg_display_line<'a>(
    line: &'a [u8],
    room: &mut i32,
    char_cells: impl Fn(&[u8]) -> i32,
    char_len: impl Fn(&[u8]) -> usize,
    mut emit: impl FnMut(&'a [u8]),
) {
    let mut i = 0usize;
    while i < line.len() {
        *room -= char_cells(&line[i..]);
        if *room < 0 {
            break;
        }
        let step = char_len(&line[i..]).max(1).min(line.len() - i);
        emit(&line[i..i + step]);
        i += step;
    }
}

#[cfg(test)]
mod tests {
    use super::{emit_reg_display_line, format_reg_type_into};

    #[test]
    fn format_reg_type_into_handles_char_line_block_and_truncation() {
        let mut buf = [0xAAu8; 16];
        assert_eq!(format_reg_type_into(0, 0, &mut buf), 1);
        assert_eq!(&buf[..2], b"v\0");

        assert_eq!(format_reg_type_into(1, 0, &mut buf), 1);
        assert_eq!(&buf[..2], b"V\0");

        assert_eq!(format_reg_type_into(2, 9, &mut buf), 3);
        assert_eq!(&buf[..4], b"\x1610\0");

        assert_eq!(format_reg_type_into(2, -5, &mut buf), 3);
        assert_eq!(&buf[..4], b"\x16-4\0");

        let mut tiny = [0xAAu8; 3];
        assert_eq!(format_reg_type_into(2, 999, &mut tiny), 2);
        assert_eq!(&tiny[..3], b"\x161\0");

        assert_eq!(format_reg_type_into(99, 0, &mut buf), 0);
        assert_eq!(buf[0], 0);
    }

    #[test]
    fn emit_reg_display_line_stops_when_room_exhausted() {
        let mut room = 3;
        let mut emitted = Vec::new();
        emit_reg_display_line(b"abcdef", &mut room, |_| 1, |_| 1, |c| emitted.push(c));
        assert_eq!(emitted, vec![&b"a"[..], &b"b"[..], &b"c"[..]]);
        assert_eq!(room, -1);

        let mut wide_room = 3;
        let mut wide_emitted = Vec::new();
        let wide = "가나다".as_bytes();
        emit_reg_display_line(wide, &mut wide_room, |_| 2, |_| 3, |c| wide_emitted.push(c));
        assert_eq!(wide_emitted, vec!["가".as_bytes()]);
        assert_eq!(wide_room, -1);
    }

    #[test]
    fn yank_linewise_promotion_and_cstr_concat() {
        assert!(super::should_promote_yank_to_linewise(
            0, 0, 0, false, false, false, 2
        ));
        assert!(super::should_promote_yank_to_linewise(
            0, 0, 0, false, true, true, 3
        ));
        assert!(!super::should_promote_yank_to_linewise(
            0, 0, 0, false, true, false, 3
        ));
        assert!(!super::should_promote_yank_to_linewise(
            0, 0, 0, true, false, false, 3
        ));
        assert!(!super::should_promote_yank_to_linewise(
            0, 0, 0, false, false, false, 1
        ));

        let mut out = [0xAAu8; 8];
        super::concat_cstr_bytes_into(&mut out, b"foo", b"bar");
        assert_eq!(&out[..7], b"foobar\0");
    }
}
