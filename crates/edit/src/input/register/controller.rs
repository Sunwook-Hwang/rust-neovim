//! Register operations own allocation and dispatch, borrowing buffer and hook state.
use super::{BlockDefinition, YankRegister, end_value, format, number_value, string_value};
use crate::{
    decoration::ApiString,
    input::buffer::OperatorArguments,
    storage::memline,
    value::{self, mbyte::Position},
};
use core::{
    ffi::{CStr, c_void},
    ptr,
};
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
    // SAFETY: Single-threaded editor runtime; `recording_events` and autocommand table are live.
    unsafe {
        crate::autocmd::dispatch::reovim_autocmd_has_event(super::reg_hf::recording_events()[2])
    }
}
pub(crate) use crate::value::operators::reovim_get_op_char as operation_character;
#[inline]
pub(crate) fn autocommands() {
    // SAFETY: Single-threaded editor runtime; `curbuf` and autocommand dispatch are live.
    unsafe {
        crate::autocmd::dispatch::reovim_autocmd_apply(
            super::reg_hf::recording_events()[2],
            ptr::null_mut(),
            ptr::null_mut(),
            false,
            *super::reg_hf::current_buffer(),
        );
    }
}
pub(crate) use crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen as update_screen;
#[inline]
pub(crate) fn yank_message(lines: usize, motion: i32, name: i32) {
    // SAFETY: Single-threaded editor runtime; `IObuff`, static format strings, and message output are live.
    unsafe {
        let mut suffix = [0u8; 100];
        if name != 0 {
            let mut args = [number_value(i64::from(name)), end_value()];
            let tr = CStr::from_ptr(
                (crate::input::prompt::prompt_hf::translate)(c" into \"%c".as_ptr().cast()).cast(),
            );
            format(&mut suffix, tr, &mut args);
        }
        let offset = if motion == 2 { 0 } else { 2 };
        let fmt = super::retired::reovim_register_plural(
            (crate::input::register::retired::YANK_FORMATS)[offset],
            (crate::input::register::retired::YANK_FORMATS)[offset + 1],
            lines,
        );
        let mut args = [
            number_value(lines as i64),
            string_value(suffix.as_ptr()),
            end_value(),
        ];
        let io_buf = core::slice::from_raw_parts_mut(
            crate::message::host::io_buffer(),
            crate::input::IO_CAPACITY,
        );
        format(io_buf, CStr::from_ptr(fmt.cast()), &mut args);
        crate::message::reovim_smsg(0);
    }
}
pub(crate) use crate::message::reovim_msg_ext_set_kind as message_kind;
#[inline]
pub(crate) fn title() {
    // SAFETY: Single-threaded editor runtime; title string is static NUL-terminated.
    unsafe {
        crate::message::reovim_msg_puts_title((crate::input::prompt::prompt_hf::translate)(
            c"\nType Name Content".as_ptr().cast(),
        ))
    }
}
pub(crate) use crate::message::reovim_message_filtered as filter;
pub(crate) use crate::message::reovim_msg_putchar as put_character;
pub(crate) use crate::message::reovim_msg_puts as put_string;
pub(crate) use crate::message::reovim_msg_puts_hl as put_highlight;
#[inline]
pub(crate) fn alternate_name(name: &mut *mut u8) -> bool {
    // SAFETY: `name` is a valid mutable pointer slot; buffer list is live on the main thread.
    unsafe {
        let mut line = 0;
        crate::value::window::reovim_buflist_name_nr(0, name, &mut line) != 0
    }
}
fn buf() -> *mut u8 {
    // SAFETY: Single-threaded editor runtime; `curbuf` is a live global buffer pointer.
    unsafe { *super::reg_hf::current_buffer() as *mut u8 }
}
fn op_start() -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `BUF_OP_START` is `b_op_start`.
    unsafe {
        buf()
            .add(crate::input::register::retired::BUF_OP_START)
            .cast()
    }
}
fn op_end() -> *mut Position {
    // SAFETY: Single-threaded editor runtime; `curbuf` is live and `BUF_OP_END` is `b_op_end`.
    unsafe {
        buf()
            .add(crate::input::register::retired::BUF_OP_END)
            .cast()
    }
}
fn contains(s: &[u8], ch: u8) -> bool {
    s.contains(&ch)
}

/// Pure Safe Rust core of `reovim_format_reg_type`: writes `"V"`, `"v"`, `"\x16<width+1>"`, or `""`
/// NUL-terminated into `out` without allocation, returning the written byte length excluding NUL.
fn format_reg_type_into(motion: i32, width: i32, out: &mut [u8]) -> usize {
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

/// # Safety
/// Output is writable for length bytes; Native's contract requires length > 1.
pub unsafe fn reovim_format_reg_type(motion: i32, width: i32, out: *mut u8, length: usize) {
    // SAFETY: Caller guarantees `out` is writable for `length` bytes (`length > 1`).
    unsafe {
        debug_assert!(length > 1);
        let buf = core::slice::from_raw_parts_mut(out, length);
        let _ = format_reg_type_into(motion, width, buf);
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

/// # Safety
/// Operator/register state and current buffer/window obey Native yank ownership.
pub unsafe fn reovim_op_yank_reg(
    o: *mut OperatorArguments,
    message: bool,
    target: *mut YankRegister,
    append: bool,
) {
    unsafe {
        let mut temporary = super::retired::EMPTY;
        let reg = if append && !(*target).lines.is_null() {
            ptr::addr_of_mut!(temporary)
        } else {
            super::reovim_free_register(target);
            target
        };
        let mut motion = (*o).motion;
        let mut line_count = (*o).line_count as usize;
        let mut last = (*o).end.line;
        let sel_is_old = **crate::startup::globals_retired::p_sel
            .get()
            .cast_const()
            .cast::<*mut u8>()
            == b'o';
        if should_promote_yank_to_linewise(
            (*o).motion,
            (*o).start.col,
            (*o).end.col,
            (*o).inclusive,
            (*o).visual,
            sel_is_old,
            line_count,
        ) {
            motion = 1;
            last -= 1;
            line_count -= 1;
        }
        (*reg).count = line_count;
        (*reg).motion = motion;
        (*reg).width = 0;
        (*reg).lines =
            crate::input::allocate(line_count * core::mem::size_of::<ApiString>()).cast();
        ptr::write_bytes((*reg).lines, 0, line_count);
        (*reg).additional = ptr::null_mut();
        (*reg).timestamp = crate::os_time::entry_os_time();
        if motion == 2 {
            (*reg).width = (*o).end_column - (*o).start_column;
            if *(*super::reg_hf::current_window() as *mut u8)
                .add(crate::input::register::retired::WIN_CURSWANT)
                .cast::<i32>()
                == i32::MAX
                && (*reg).width > 0
            {
                (*reg).width -= 1;
            }
        }
        let mut block = EMPTY_BLOCK_DEF;
        for (index, line) in ((*o).start.line..=last).enumerate() {
            match motion {
                2 => {
                    block_prepare(&mut *o, &mut block, line, false);
                    super::reovim_yank_copy_line(reg, &mut block, index, (*o).exclude_whitespace);
                }
                1 => {
                    let text = memline::reovim_ml_get(line);
                    let size = memline::reovim_ml_length(line) as usize;
                    *(*reg).lines.add(index) = ApiString {
                        data: super::duplicate(if size == 0 || text.is_null() {
                            &[]
                        } else {
                            core::slice::from_raw_parts(text, size)
                        }),
                        size,
                    };
                }
                0 => {
                    character_prepare((*o).start, (*o).end, &mut block, line, (*o).inclusive);
                    block.text_length = block
                        .text_length
                        .min(CStr::from_ptr(block.text.cast()).to_bytes().len() as i32);
                    super::reovim_yank_copy_line(reg, &mut block, index, false);
                }
                _ => std::process::abort(),
            }
        }
        if target != reg {
            let mut index = (*target).count;
            let new_lines =
                crate::input::allocate((index + (*reg).count) * core::mem::size_of::<ApiString>())
                    .cast::<ApiString>();
            ptr::copy_nonoverlapping((*target).lines, new_lines, index);
            crate::input::free((*target).lines.cast());
            (*target).lines = new_lines;
            if motion == 1 {
                (*target).motion = 1;
            }
            let mut start = 0;
            if (*target).motion == 0
                && !contains(
                    CStr::from_ptr(
                        (*crate::startup::globals_retired::p_cpo
                            .get()
                            .cast_const()
                            .cast::<*mut u8>())
                        .cast(),
                    )
                    .to_bytes(),
                    b'>',
                )
            {
                index -= 1;
                let old = *new_lines.add(index);
                let first = *(*reg).lines;
                let total_len = old.size + first.size;
                let output = crate::input::allocate(total_len + 1).cast::<u8>();
                let prefix = CStr::from_ptr(old.data.cast()).to_bytes();
                let suffix = CStr::from_ptr(first.data.cast()).to_bytes();
                let out_slice = core::slice::from_raw_parts_mut(output, total_len + 1);
                concat_cstr_bytes_into(out_slice, prefix, suffix);
                crate::input::free(old.data.cast());
                *new_lines.add(index) = ApiString {
                    data: output,
                    size: total_len,
                };
                index += 1;
                crate::input::free(first.data.cast());
                *(*reg).lines = ApiString {
                    data: ptr::null_mut(),
                    size: 0,
                };
                start = 1;
            }
            for item in start..(*reg).count {
                *new_lines.add(index) = *(*reg).lines.add(item);
                index += 1;
            }
            (*target).count = index;
            crate::input::free((*reg).lines.cast());
        }
        if message {
            let reported = if motion == 0 && line_count == 1 {
                0
            } else {
                line_count
            };
            if reported
                > *crate::startup::globals_retired::p_report
                    .get()
                    .cast_const()
                    .cast::<i64>() as usize
            {
                update_top(*super::reg_hf::current_window());
                if reovim_base::editor_globals::must_redraw() != 0 {
                    update_screen();
                }
                yank_message(reported, motion, (*o).register);
            }
        }
        if *crate::startup::globals_retired::cmdmod
            .get()
            .cast_const()
            .cast::<i32>()
            & 0x800
            == 0
        {
            *op_start() = (*o).start;
            *op_end() = (*o).end;
            if motion == 1 {
                (*op_start()).col = 0;
                (*op_end()).col = i32::MAX;
            }
            if motion != 1 && !(*o).inclusive {
                memline::reovim_ml_decrement_skip(op_end());
            }
        }
    }
}

/// # Safety
/// Register strings and event state remain owned through Native autocommand reentry.
pub unsafe fn reovim_do_autocmd_textyankpost(o: *mut OperatorArguments, reg: *mut YankRegister) {
    unsafe {
        if !has_event() {
            return;
        }
        let Some(_yank_guard) = super::YankPostGuard::try_enter() else {
            return;
        };
        let mut saved = crate::input::empty_saved_event();
        let dict = value::expression::evaluator::parser::reovim_get_v_event(&mut saved);
        let list = value::reovim_tv_list_alloc((*reg).count as isize);
        for index in 0..(*reg).count {
            let string = &*(*reg).lines.add(index);
            value::reovim_tv_list_append_string(list, string.data, string.size as i32 as isize);
        }
        (*list).lock = 2;
        value::reovim_tv_dict_add_list(dict, c"regcontents".as_ptr().cast(), 11, list);
        let mut text = [0u8; 34];
        reovim_format_reg_type((*reg).motion, (*reg).width, text.as_mut_ptr(), text.len());
        value::reovim_tv_dict_add_str_len(dict, c"regtype".as_ptr().cast(), 7, text.as_ptr(), -1);
        text[0] = (*o).register as u8;
        text[1] = 0;
        value::reovim_tv_dict_add_str_len(dict, c"regname".as_ptr().cast(), 7, text.as_ptr(), -1);
        value::reovim_tv_dict_add_bool(
            dict,
            c"inclusive".as_ptr().cast(),
            9,
            i32::from((*o).inclusive),
        );
        text[0] = operation_character((*o).operation) as u8;
        text[1] = 0;
        value::reovim_tv_dict_add_str_len(dict, c"operator".as_ptr().cast(), 8, text.as_ptr(), -1);
        value::reovim_tv_dict_add_bool(dict, c"visual".as_ptr().cast(), 6, i32::from((*o).visual));
        value::reovim_tv_dict_set_keys_readonly(dict);
        *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>() += 1;
        autocommands();
        *crate::startup::globals_retired::textlock
            .get()
            .cast::<i32>() -= 1;
        value::expression::evaluator::parser::reovim_restore_v_event(dict, &mut saved);
    }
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
        message_kind(c"list_cmd".as_ptr().cast());
        reovim_base::editor_globals::set_msg_ext_skip_flush(true);
        title();
        for index in -1..39 {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            let name = super::name(index) as i32;
            if !argument.is_null()
                && !contains(CStr::from_ptr(argument.cast()).to_bytes(), name as u8)
            {
                continue;
            }
            let kind = match super::reovim_get_reg_type(name, ptr::null_mut()) {
                1 => b'l',
                0 => b'c',
                _ => b'b',
            };
            let prev = super::previous_reg_get();
            let mut reg = if index == -1 && !prev.is_null() {
                prev
            } else {
                super::reg_hf::registers().add(index.max(0) as usize)
            };
            super::super::clipboard::reovim_clipboard_get(name, &mut reg, true);
            if name == value::mbyte::reovim_mb_tolower(reovim_base::editor_globals::redir_reg())
                || (reovim_base::editor_globals::redir_reg() == 34 && reg == prev)
            {
                continue;
            }
            if !(*reg).lines.is_null() {
                let show = (*reg).count == 0
                    || (0..(*reg).count).any(|i| !filter((*(*reg).lines.add(i)).data));
                if show {
                    put_character(10);
                    put_string(c"  ".as_ptr().cast());
                    put_character(kind as i32);
                    put_string(c"  \"".as_ptr().cast());
                    put_character(name);
                    put_string(c"   ".as_ptr().cast());
                    let mut room = *crate::input::input_hf::columns() - 11;
                    for index in 0..(*reg).count {
                        if room <= 1 {
                            break;
                        }
                        if index != 0 {
                            put_highlight(
                                c"^J".as_ptr().cast(),
                                crate::input::register::retired::HLF_8,
                                false,
                            );
                            room -= 2;
                        }
                        let text = (*(*reg).lines.add(index)).data;
                        let line = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                        emit_reg_display_line(
                            line,
                            &mut room,
                            |rest| value::expression::text::reovim_ptr2cells(rest.as_ptr()),
                            |rest| {
                                crate::grapheme::reovim_utfc_ptr2len(
                                    rest.as_ptr(),
                                    crate::value::mbyte::retired::utf_composinglike,
                                ) as usize
                            },
                            |chunk| {
                                super::host::outtrans(chunk.as_ptr(), chunk.len() as i32, 0, false);
                            },
                        );
                    }
                    if room > 1 && (*reg).motion == 1 {
                        put_highlight(
                            c"^J".as_ptr().cast(),
                            crate::input::register::retired::HLF_8,
                            false,
                        );
                    }
                }
                super::super::os::reovim_os_breakcheck();
            }
        }
        let insert = super::super::edit::reovim_get_last_insert();
        let last_cmdline = reovim_base::editor_globals::LAST_CMDLINE.get();
        for index in 0..3 {
            let (name, text, skip, prefix) = match index {
                0 => (b'.', insert.data, true, c"\n  c  \".   ".as_ptr()),
                1 => (
                    b':',
                    last_cmdline
                        .as_deref()
                        .map_or(ptr::null_mut(), |c| c.as_ptr().cast_mut().cast()),
                    false,
                    c"\n  c  \":   ".as_ptr(),
                ),
                _ => (
                    b'%',
                    *buf().add(super::FILENAME_OFFSET).cast::<*mut u8>(),
                    false,
                    c"\n  c  \"%   ".as_ptr(),
                ),
            };
            if !text.is_null()
                && (argument.is_null()
                    || contains(CStr::from_ptr(argument.cast()).to_bytes(), name))
                && !reovim_base::editor_globals::got_int()
                && !filter(text)
            {
                put_string(prefix.cast());
                super::reovim_dis_msg(text, skip);
            }
        }
        // Preserve the Native '%' filter for the alternate-name row.
        if (argument.is_null() || contains(CStr::from_ptr(argument.cast()).to_bytes(), b'%'))
            && !reovim_base::editor_globals::got_int()
        {
            let mut name = ptr::null_mut();
            if alternate_name(&mut name) && !filter(name) {
                put_string(c"\n  c  \"#   ".as_ptr().cast());
                super::reovim_dis_msg(name, false);
            }
        }
        let search = super::retired::last_search_pat();
        if !search.is_null()
            && (argument.is_null() || contains(CStr::from_ptr(argument.cast()).to_bytes(), b'/'))
            && !reovim_base::editor_globals::got_int()
            && !filter(search)
        {
            put_string(c"\n  c  \"/   ".as_ptr().cast());
            super::reovim_dis_msg(super::retired::last_search_pat(), false);
        }
        super::with_expr_line_cstr(|expr| {
            if let Some(expression) = expr
                && (argument.is_null()
                    || contains(CStr::from_ptr(argument.cast()).to_bytes(), b'='))
                && !reovim_base::editor_globals::got_int()
                && !filter(expression)
            {
                put_string(c"\n  c  \"=   ".as_ptr().cast());
                super::reovim_dis_msg(expression, false);
            }
        });
        reovim_base::editor_globals::set_msg_ext_skip_flush(false);
    }
}

pub(crate) use crate::cursor::viewport::scroll::reovim_update_topline as update_top;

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
