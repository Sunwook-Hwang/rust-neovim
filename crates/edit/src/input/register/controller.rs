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
    mem::MaybeUninit,
    ptr,
};
#[inline]
pub(crate) unsafe fn block_prepare(
    oap: *mut OperatorArguments,
    bdp: *mut BlockDefinition,
    lnum: i32,
    is_del: bool,
) {
    // SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
    unsafe { crate::value::operators::reovim_block_prep(oap.cast(), bdp.cast(), lnum, is_del) }
}
#[inline]
pub(crate) unsafe fn character_prepare(
    start: Position,
    end: Position,
    bdp: *mut BlockDefinition,
    lnum: i32,
    inclusive: bool,
) {
    unsafe {
        crate::value::operators::reovim_charwise_block_prep(start, end, bdp.cast(), lnum, inclusive)
    }
}
#[inline]
pub(crate) unsafe fn has_event() -> bool {
    unsafe {
        crate::autocmd::dispatch::reovim_autocmd_has_event(super::reg_hf::recording_events()[2])
    }
}
#[inline]
pub(crate) unsafe fn operation_character(optype: i32) -> i32 {
    unsafe { crate::value::operators::reovim_get_op_char(optype) }
}
#[inline]
pub(crate) unsafe fn autocommands() {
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
#[inline]
pub(crate) unsafe fn update_screen() -> i32 {
    unsafe { crate::upcalls_l6_screen::reovim_upcall_l6s_update_screen() }
}
#[inline]
pub(crate) unsafe fn yank_message(lines: usize, motion: i32, name: i32) {
    unsafe {
        let mut suffix = [0u8; 100];
        if name != 0 {
            let mut args = [number_value(i64::from(name)), end_value()];
            format(
                suffix.as_mut_ptr(),
                suffix.len(),
                (crate::input::prompt::prompt_hf::translate)(c" into \"%c".as_ptr().cast()),
                args.as_mut_ptr(),
            );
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
        format(
            crate::message::host::io_buffer(),
            crate::input::IO_CAPACITY,
            fmt,
            args.as_mut_ptr(),
        );
        crate::message::reovim_smsg(0);
    }
}
#[inline]
pub(crate) unsafe fn message_kind(text: *const u8) {
    unsafe { crate::message::reovim_msg_ext_set_kind(text) }
}
#[inline]
pub(crate) unsafe fn title() {
    unsafe {
        crate::message::reovim_msg_puts_title((crate::input::prompt::prompt_hf::translate)(
            c"\nType Name Content".as_ptr().cast(),
        ))
    }
}
#[inline]
pub(crate) unsafe fn put_character(code: i32) {
    unsafe { crate::message::reovim_msg_putchar(code) }
}
#[inline]
pub(crate) unsafe fn put_string(text: *const u8) {
    unsafe { crate::message::reovim_msg_puts(text) }
}
#[inline]
pub(crate) unsafe fn put_highlight(text: *const u8, highlight: i32, history: bool) {
    unsafe { crate::message::reovim_msg_puts_hl(text, highlight, history) }
}
#[inline]
pub(crate) unsafe fn filter(text: *const u8) -> bool {
    unsafe { crate::message::reovim_message_filtered(text) }
}
#[inline]
pub(crate) unsafe fn alternate_name(name: *mut *mut u8) -> bool {
    unsafe {
        let mut line = 0;
        crate::value::window::reovim_buflist_name_nr(0, name, &mut line) != 0
    }
}
unsafe fn buf() -> *mut u8 {
    unsafe { *super::reg_hf::current_buffer() as *mut u8 }
}
unsafe fn op_start() -> *mut Position {
    unsafe {
        buf()
            .add(crate::input::register::retired::BUF_OP_START)
            .cast()
    }
}
unsafe fn op_end() -> *mut Position {
    unsafe {
        buf()
            .add(crate::input::register::retired::BUF_OP_END)
            .cast()
    }
}
unsafe fn contains(mut s: *const u8, ch: u8) -> bool {
    unsafe {
        while *s != 0 {
            if *s == ch {
                return true;
            }
            s = s.add(1);
        }
        false
    }
}

/// # Safety
/// Output is writable for length bytes; Native's contract requires length > 1.
pub unsafe extern "C" fn reovim_format_reg_type(
    motion: i32,
    width: i32,
    out: *mut u8,
    length: usize,
) {
    unsafe {
        debug_assert!(length > 1);
        match motion {
            1 => {
                *out = b'V';
                *out.add(1) = 0;
            }
            0 => {
                *out = b'v';
                *out.add(1) = 0;
            }
            2 => {
                // Bounded decimal output without allocation or a libc format call.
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
                    if index + 1 < length {
                        *out.add(index) = byte;
                        index += 1;
                    }
                }
                *out.add(index) = 0;
            }
            _ => {
                *out = 0;
            }
        }
    }
}

/// # Safety
/// Operator/register state and current buffer/window obey Native yank ownership.
pub unsafe extern "C" fn reovim_op_yank_reg(
    o: *mut OperatorArguments,
    message: bool,
    target: *mut YankRegister,
    append: bool,
) {
    unsafe {
        let mut temporary: YankRegister = core::mem::zeroed();
        let reg = if append && !(*target).lines.is_null() {
            ptr::addr_of_mut!(temporary)
        } else {
            super::reovim_free_register(target);
            target
        };
        let mut motion = (*o).motion;
        let mut line_count = (*o).line_count as usize;
        let mut last = (*o).end.line;
        if (*o).motion == 0
            && (*o).start.col == 0
            && !(*o).inclusive
            && (!(*o).visual
                || **crate::startup::globals_retired::p_sel
                    .get()
                    .cast_const()
                    .cast::<*mut u8>()
                    == b'o')
            && (*o).end.col == 0
            && line_count > 1
        {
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
        let mut block: BlockDefinition = core::mem::zeroed();
        for (index, line) in ((*o).start.line..=last).enumerate() {
            match motion {
                2 => {
                    block_prepare(o, &mut block, line, false);
                    super::reovim_yank_copy_line(reg, &mut block, index, (*o).exclude_whitespace);
                }
                1 => {
                    let text = memline::reovim_ml_get(line);
                    let size = memline::reovim_ml_length(line) as usize;
                    *(*reg).lines.add(index) = ApiString {
                        data: super::duplicate(text, size),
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
                    *crate::startup::globals_retired::p_cpo
                        .get()
                        .cast_const()
                        .cast::<*mut u8>(),
                    b'>',
                )
            {
                index -= 1;
                let old = *new_lines.add(index);
                let first = *(*reg).lines;
                let output = crate::input::allocate(old.size + first.size + 1).cast::<u8>();
                let prefix = CStr::from_ptr(old.data.cast()).to_bytes_with_nul();
                ptr::copy_nonoverlapping(prefix.as_ptr(), output, prefix.len());
                let suffix = CStr::from_ptr(first.data.cast()).to_bytes_with_nul();
                ptr::copy_nonoverlapping(suffix.as_ptr(), output.add(old.size), suffix.len());
                crate::input::free(old.data.cast());
                *new_lines.add(index) = ApiString {
                    data: output,
                    size: old.size + first.size,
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
                if *crate::startup::globals_retired::must_redraw
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    != 0
                {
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
pub unsafe extern "C" fn reovim_do_autocmd_textyankpost(
    o: *mut OperatorArguments,
    reg: *mut YankRegister,
) {
    unsafe {
        if *crate::input::register::retired::reovim_yank_recursive
            .get()
            .cast::<bool>()
            || !has_event()
        {
            return;
        }
        *crate::input::register::retired::reovim_yank_recursive
            .get()
            .cast::<bool>() = true;
        let mut saved = MaybeUninit::<value::expression::evaluator::parser::SavedEvent>::uninit();
        let dict = value::expression::evaluator::parser::reovim_get_v_event(saved.as_mut_ptr());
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
        value::expression::evaluator::parser::reovim_restore_v_event(dict, saved.as_mut_ptr());
        *crate::input::register::retired::reovim_yank_recursive
            .get()
            .cast::<bool>() = false;
    }
}

/// # Safety
/// Ex argument and message/register state obey Native listing and filtering contracts.
pub unsafe extern "C" fn reovim_ex_display(ex: *mut c_void) {
    unsafe {
        let mut argument = *(ex
            .cast::<u8>()
            .add(crate::input::EX_ARGUMENT)
            .cast::<*mut u8>());
        if !argument.is_null() && *argument == 0 {
            argument = ptr::null_mut();
        }
        message_kind(c"list_cmd".as_ptr().cast());
        *crate::startup::globals_retired::msg_ext_skip_flush
            .get()
            .cast::<bool>() = true;
        title();
        for index in -1..39 {
            if *crate::input::input_hf::interrupted() {
                break;
            }
            let name = super::name(index) as i32;
            if !argument.is_null() && !contains(argument, name as u8) {
                continue;
            }
            let kind = match super::reovim_get_reg_type(name, ptr::null_mut()) {
                1 => b'l',
                0 => b'c',
                _ => b'b',
            };
            let mut reg = if index == -1 && !(*super::reg_hf::previous()).is_null() {
                *super::reg_hf::previous()
            } else {
                super::reg_hf::registers().add(index.max(0) as usize)
            };
            super::super::clipboard::reovim_clipboard_get(name, &mut reg, true);
            if name
                == value::mbyte::reovim_mb_tolower(
                    *crate::startup::globals_retired::redir_reg
                        .get()
                        .cast_const()
                        .cast::<i32>(),
                )
                || (*crate::startup::globals_retired::redir_reg
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    == 34
                    && reg == *super::reg_hf::previous())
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
                        let mut text = (*(*reg).lines.add(index)).data;
                        while *text != 0 {
                            room -= value::expression::text::reovim_ptr2cells(text);
                            if room < 0 {
                                break;
                            }
                            let length = crate::grapheme::reovim_utfc_ptr2len(
                                text,
                                crate::value::mbyte::retired::utf_composinglike,
                            );
                            super::host::outtrans(text, length, 0, false);
                            text = text.add(length as usize);
                        }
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
        for index in 0..3 {
            let (name, text, skip, prefix) = match index {
                0 => (b'.', insert.data, true, c"\n  c  \".   ".as_ptr()),
                1 => (
                    b':',
                    *super::reg_hf::last_command(),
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
                && (argument.is_null() || contains(argument, name))
                && !*crate::input::input_hf::interrupted()
                && !filter(text)
            {
                put_string(prefix.cast());
                super::reovim_dis_msg(text, skip);
            }
        }
        // Preserve the Native '%' filter for the alternate-name row.
        if (argument.is_null() || contains(argument, b'%'))
            && !*crate::input::input_hf::interrupted()
        {
            let mut name = ptr::null_mut();
            if alternate_name(&mut name) && !filter(name) {
                put_string(c"\n  c  \"#   ".as_ptr().cast());
                super::reovim_dis_msg(name, false);
            }
        }
        let search = super::retired::last_search_pat();
        if !search.is_null()
            && (argument.is_null() || contains(argument, b'/'))
            && !*crate::input::input_hf::interrupted()
            && !filter(search)
        {
            put_string(c"\n  c  \"/   ".as_ptr().cast());
            super::reovim_dis_msg(super::retired::last_search_pat(), false);
        }
        let expression = *super::reg_hf::expression();
        if !expression.is_null()
            && (argument.is_null() || contains(argument, b'='))
            && !*crate::input::input_hf::interrupted()
            && !filter(expression)
        {
            put_string(c"\n  c  \"=   ".as_ptr().cast());
            super::reovim_dis_msg(expression, false);
        }
        *crate::startup::globals_retired::msg_ext_skip_flush
            .get()
            .cast::<bool>() = false;
    }
}

#[inline]
pub(crate) unsafe fn update_top(a0: *mut c_void) {
    unsafe { crate::cursor::viewport::scroll::reovim_update_topline(a0) }
}
