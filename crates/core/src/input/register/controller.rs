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
#[repr(C)]
pub struct ControllerHost {
    pub memline: *const memline::Host,
    pub operation_start: usize,
    pub operation_end: usize,
    pub cursor_want: usize,
    pub highlight: i32,
    pub yank_formats: [*const u8; 4],
}
impl ControllerHost {
    #[inline]
    pub(crate) unsafe fn block_prepare(
        &self,
        oap: *mut OperatorArguments,
        bdp: *mut BlockDefinition,
        lnum: i32,
        is_del: bool,
    ) {
        unsafe {
            crate::value::operators::reovim_block_prep(
                oap.cast(),
                bdp.cast(),
                lnum,
                is_del,
                crate::host_tables::ops(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn character_prepare(
        &self,
        start: Position,
        end: Position,
        bdp: *mut BlockDefinition,
        lnum: i32,
        inclusive: bool,
    ) {
        unsafe {
            crate::value::operators::reovim_charwise_block_prep(
                start,
                end,
                bdp.cast(),
                lnum,
                inclusive,
                crate::host_tables::ops(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn has_event(&self) -> bool {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_has_event(
                (*(&raw const crate::input::register::retired::reovim_register_host)
                    .cast::<crate::input::register::RegisterHost>())
                .recording_events[2],
                crate::host_tables::autocmd_dispatch(),
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn operation_character(&self, optype: i32) -> i32 {
        unsafe { crate::value::operators::reovim_get_op_char(optype, crate::host_tables::ops()) }
    }
    #[inline]
    pub(crate) unsafe fn autocommands(&self) {
        unsafe {
            crate::autocmd::dispatch::reovim_autocmd_apply(
                (*(&raw const crate::input::register::retired::reovim_register_host)
                    .cast::<crate::input::register::RegisterHost>())
                .recording_events[2],
                ptr::null_mut(),
                ptr::null_mut(),
                false,
                *(*(&raw const crate::input::register::retired::reovim_register_host)
                    .cast::<crate::input::register::RegisterHost>())
                .current_buffer,
                crate::host_tables::autocmd_dispatch(),
            );
        }
    }
    #[inline]
    pub(crate) unsafe fn update_screen(&self) -> i32 {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            crate::screen::reovim_update_screen((*m).screen)
        }
    }
    #[inline]
    pub(crate) unsafe fn yank_message(&self, lines: usize, motion: i32, name: i32) {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            let mut suffix = [0u8; 100];
            if name != 0 {
                let mut args = [number_value(i64::from(name)), end_value()];
                format(
                    suffix.as_mut_ptr(),
                    suffix.len(),
                    ((*(*m).prompt_input).translate)(c" into \"%c".as_ptr().cast()),
                    args.as_mut_ptr(),
                    m,
                );
            }
            let offset = if motion == 2 { 0 } else { 2 };
            let fmt = super::retired::reovim_register_plural(
                self.yank_formats[offset],
                self.yank_formats[offset + 1],
                lines,
            );
            let mut args = [
                number_value(lines as i64),
                string_value(suffix.as_ptr()),
                end_value(),
            ];
            format((*m).io_buffer, (*m).io_capacity, fmt, args.as_mut_ptr(), m);
            crate::message::reovim_smsg(0, m);
        }
    }
    #[inline]
    pub(crate) unsafe fn message_kind(&self, text: *const u8) {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            crate::message::reovim_msg_ext_set_kind(text, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn title(&self) {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            crate::message::reovim_msg_puts_title(
                ((*(*m).prompt_input).translate)(c"\nType Name Content".as_ptr().cast()),
                m,
            )
        }
    }
    #[inline]
    pub(crate) unsafe fn put_character(&self, code: i32) {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            crate::message::reovim_msg_putchar(code, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn put_string(&self, text: *const u8) {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            crate::message::reovim_msg_puts(text, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn put_highlight(&self, text: *const u8, highlight: i32, history: bool) {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            crate::message::reovim_msg_puts_hl(text, highlight, history, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn filter(&self, text: *const u8) -> bool {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            crate::message::reovim_message_filtered(text, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn alternate_name(&self, name: *mut *mut u8) -> bool {
        unsafe {
            let m = (*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .input)
                .messages;
            let mut line = 0;
            crate::value::window::reovim_buflist_name_nr(0, name, &mut line, (*(*m).screen).windows)
                != 0
        }
    }
}
unsafe fn buf() -> *mut u8 {
    unsafe {
        *(*(&raw const crate::input::register::retired::reovim_register_host)
            .cast::<crate::input::register::RegisterHost>())
        .current_buffer as *mut u8
    }
}
unsafe fn op_start(h: &ControllerHost) -> *mut Position {
    unsafe { buf().add(h.operation_start).cast() }
}
unsafe fn op_end(h: &ControllerHost) -> *mut Position {
    unsafe { buf().add(h.operation_end).cast() }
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
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_op_yank_reg(
    o: *mut OperatorArguments,
    message: bool,
    target: *mut YankRegister,
    append: bool,
    host: *const ControllerHost,
) {
    unsafe {
        let h = &*host;
        let r = &*(&raw const crate::input::register::retired::reovim_register_host)
            .cast::<crate::input::register::RegisterHost>();
        let alloc = &*r.input;
        let mut temporary: YankRegister = core::mem::zeroed();
        let reg = if append && !(*target).lines.is_null() {
            ptr::addr_of_mut!(temporary)
        } else {
            super::reovim_free_register(target, r);
            target
        };
        let mut motion = (*o).motion;
        let mut line_count = (*o).line_count as usize;
        let mut last = (*o).end.line;
        if (*o).motion == 0
            && (*o).start.col == 0
            && !(*o).inclusive
            && (!(*o).visual
                || **(&raw const crate::startup::globals_retired::p_sel).cast::<*mut u8>() == b'o')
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
        (*reg).lines = alloc
            .allocate(line_count * core::mem::size_of::<ApiString>())
            .cast();
        ptr::write_bytes((*reg).lines, 0, line_count);
        (*reg).additional = ptr::null_mut();
        (*reg).timestamp = (alloc.time)();
        if motion == 2 {
            (*reg).width = (*o).end_column - (*o).start_column;
            if *(*r.current_window as *mut u8)
                .add(h.cursor_want)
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
                    h.block_prepare(o, &mut block, line, false);
                    super::reovim_yank_copy_line(
                        reg,
                        &mut block,
                        index,
                        (*o).exclude_whitespace,
                        r,
                    );
                }
                1 => {
                    let text = memline::reovim_ml_get(line, h.memline);
                    let size = memline::reovim_ml_length(line, h.memline) as usize;
                    *(*reg).lines.add(index) = ApiString {
                        data: super::duplicate(r, text, size),
                        size,
                    };
                }
                0 => {
                    h.character_prepare((*o).start, (*o).end, &mut block, line, (*o).inclusive);
                    block.text_length = block
                        .text_length
                        .min(CStr::from_ptr(block.text.cast()).to_bytes().len() as i32);
                    super::reovim_yank_copy_line(reg, &mut block, index, false, r);
                }
                _ => std::process::abort(),
            }
        }
        if target != reg {
            let mut index = (*target).count;
            let new_lines = alloc
                .allocate((index + (*reg).count) * core::mem::size_of::<ApiString>())
                .cast::<ApiString>();
            ptr::copy_nonoverlapping((*target).lines, new_lines, index);
            alloc.free((*target).lines.cast());
            (*target).lines = new_lines;
            if motion == 1 {
                (*target).motion = 1;
            }
            let mut start = 0;
            if (*target).motion == 0
                && !contains(
                    *(&raw const crate::startup::globals_retired::p_cpo).cast::<*mut u8>(),
                    b'>',
                )
            {
                index -= 1;
                let old = *new_lines.add(index);
                let first = *(*reg).lines;
                let output = alloc.allocate(old.size + first.size + 1).cast::<u8>();
                let prefix = CStr::from_ptr(old.data.cast()).to_bytes_with_nul();
                ptr::copy_nonoverlapping(prefix.as_ptr(), output, prefix.len());
                let suffix = CStr::from_ptr(first.data.cast()).to_bytes_with_nul();
                ptr::copy_nonoverlapping(suffix.as_ptr(), output.add(old.size), suffix.len());
                alloc.free(old.data.cast());
                *new_lines.add(index) = ApiString {
                    data: output,
                    size: old.size + first.size,
                };
                index += 1;
                alloc.free(first.data.cast());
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
            alloc.free((*reg).lines.cast());
        }
        if message {
            let reported = if motion == 0 && line_count == 1 {
                0
            } else {
                line_count
            };
            if reported
                > *(&raw const crate::startup::globals_retired::p_report).cast::<i64>() as usize
            {
                h.update_top(*r.current_window);
                if *(&raw const crate::startup::globals_retired::must_redraw).cast::<i32>() != 0 {
                    h.update_screen();
                }
                h.yank_message(reported, motion, (*o).register);
            }
        }
        if *(&raw const crate::startup::globals_retired::cmdmod).cast::<i32>() & 0x800 == 0 {
            *op_start(h) = (*o).start;
            *op_end(h) = (*o).end;
            if motion == 1 {
                (*op_start(h)).col = 0;
                (*op_end(h)).col = i32::MAX;
            }
            if motion != 1 && !(*o).inclusive {
                memline::reovim_ml_decrement_skip(op_end(h), h.memline);
            }
        }
    }
}

/// # Safety
/// Register strings and event state remain owned through Native autocommand reentry.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_do_autocmd_textyankpost(
    o: *mut OperatorArguments,
    reg: *mut YankRegister,
    host: *const ControllerHost,
) {
    unsafe {
        let h = &*host;
        if *(&raw mut crate::input::register::retired::reovim_yank_recursive).cast::<bool>()
            || !h.has_event()
        {
            return;
        }
        *(&raw mut crate::input::register::retired::reovim_yank_recursive).cast::<bool>() = true;
        let v = (*(&raw const crate::input::register::retired::reovim_register_host)
            .cast::<crate::input::register::RegisterHost>())
        .values;
        let mut saved = MaybeUninit::<value::expression::evaluator::parser::SavedEvent>::uninit();
        let dict = value::expression::evaluator::parser::reovim_get_v_event(
            (&raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host)
                .cast::<crate::value::expression::evaluator::EvaluatorHost>(),
            saved.as_mut_ptr(),
        );
        let list = value::reovim_tv_list_alloc(v, (*reg).count as isize);
        for index in 0..(*reg).count {
            let string = &*(*reg).lines.add(index);
            value::reovim_tv_list_append_string(v, list, string.data, string.size as i32 as isize);
        }
        (*list).lock = 2;
        value::reovim_tv_dict_add_list(v, dict, c"regcontents".as_ptr().cast(), 11, list);
        let mut text = [0u8; 34];
        reovim_format_reg_type((*reg).motion, (*reg).width, text.as_mut_ptr(), text.len());
        value::reovim_tv_dict_add_str_len(
            v,
            dict,
            c"regtype".as_ptr().cast(),
            7,
            text.as_ptr(),
            -1,
        );
        text[0] = (*o).register as u8;
        text[1] = 0;
        value::reovim_tv_dict_add_str_len(
            v,
            dict,
            c"regname".as_ptr().cast(),
            7,
            text.as_ptr(),
            -1,
        );
        value::reovim_tv_dict_add_bool(
            v,
            dict,
            c"inclusive".as_ptr().cast(),
            9,
            i32::from((*o).inclusive),
        );
        text[0] = h.operation_character((*o).operation) as u8;
        text[1] = 0;
        value::reovim_tv_dict_add_str_len(
            v,
            dict,
            c"operator".as_ptr().cast(),
            8,
            text.as_ptr(),
            -1,
        );
        value::reovim_tv_dict_add_bool(
            v,
            dict,
            c"visual".as_ptr().cast(),
            6,
            i32::from((*o).visual),
        );
        value::reovim_tv_dict_set_keys_readonly(v, dict);
        *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>() += 1;
        h.autocommands();
        *(&raw mut crate::startup::globals_retired::textlock).cast::<i32>() -= 1;
        value::expression::evaluator::parser::reovim_restore_v_event(
            (&raw const crate::value::expression::evaluator::vars::retired::reovim_evaluator_host)
                .cast::<crate::value::expression::evaluator::EvaluatorHost>(),
            dict,
            saved.as_mut_ptr(),
        );
        *(&raw mut crate::input::register::retired::reovim_yank_recursive).cast::<bool>() = false;
    }
}

/// # Safety
/// Ex argument and message/register state obey Native listing and filtering contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ex_display(ex: *mut c_void, host: *const ControllerHost) {
    unsafe {
        let h = &*host;
        let r = &*(&raw const crate::input::register::retired::reovim_register_host)
            .cast::<crate::input::register::RegisterHost>();
        let input = &*r.input;
        let mut argument = *(ex.cast::<u8>().add(input.ex_argument).cast::<*mut u8>());
        if !argument.is_null() && *argument == 0 {
            argument = ptr::null_mut();
        }
        h.message_kind(c"list_cmd".as_ptr().cast());
        *(&raw mut crate::startup::globals_retired::msg_ext_skip_flush).cast::<bool>() = true;
        h.title();
        for index in -1..39 {
            if *input.interrupted {
                break;
            }
            let name = super::name(index) as i32;
            if !argument.is_null() && !contains(argument, name as u8) {
                continue;
            }
            let kind = match super::reovim_get_reg_type(name, ptr::null_mut(), r) {
                1 => b'l',
                0 => b'c',
                _ => b'b',
            };
            let mut reg = if index == -1 && !(*r.previous).is_null() {
                *r.previous
            } else {
                r.registers.add(index.max(0) as usize)
            };
            super::super::clipboard::reovim_clipboard_get(name, &mut reg, true);
            if name
                == value::mbyte::reovim_mb_tolower(
                    *(&raw const crate::startup::globals_retired::redir_reg).cast::<i32>(),
                    (*r.options).mbyte,
                )
                || (*(&raw const crate::startup::globals_retired::redir_reg).cast::<i32>() == 34
                    && reg == *r.previous)
            {
                continue;
            }
            if !(*reg).lines.is_null() {
                let show = (*reg).count == 0
                    || (0..(*reg).count).any(|i| !h.filter((*(*reg).lines.add(i)).data));
                if show {
                    h.put_character(10);
                    h.put_string(c"  ".as_ptr().cast());
                    h.put_character(kind as i32);
                    h.put_string(c"  \"".as_ptr().cast());
                    h.put_character(name);
                    h.put_string(c"   ".as_ptr().cast());
                    let mut room = *input.columns - 11;
                    for index in 0..(*reg).count {
                        if room <= 1 {
                            break;
                        }
                        if index != 0 {
                            h.put_highlight(c"^J".as_ptr().cast(), h.highlight, false);
                            room -= 2;
                        }
                        let mut text = (*(*reg).lines.add(index)).data;
                        while *text != 0 {
                            room -= value::expression::text::reovim_ptr2cells((&raw const crate::value::expression::text::retired::reovim_text_host).cast::<crate::value::expression::text::TextHost>(), text);
                            if room < 0 {
                                break;
                            }
                            let length = crate::grapheme::reovim_utfc_ptr2len(
                                text,
                                (*(*r.options).mbyte).compose,
                            );
                            r.outtrans(text, length, 0, false);
                            text = text.add(length as usize);
                        }
                    }
                    if room > 1 && (*reg).motion == 1 {
                        h.put_highlight(c"^J".as_ptr().cast(), h.highlight, false);
                    }
                }
                super::super::os::reovim_os_breakcheck((*(*r.buffers).reader).os);
            }
        }
        let edit = &*(*(*(*(*(*r.buffers).reader).insert_ui).text).controller).lifecycle;
        let insert = super::super::edit::reovim_get_last_insert((*edit.arrow).edit);
        for index in 0..3 {
            let (name, text, skip, prefix) = match index {
                0 => (b'.', insert.data, true, c"\n  c  \".   ".as_ptr()),
                1 => (b':', *r.last_command, false, c"\n  c  \":   ".as_ptr()),
                _ => (
                    b'%',
                    *buf().add(r.filename_offset).cast::<*mut u8>(),
                    false,
                    c"\n  c  \"%   ".as_ptr(),
                ),
            };
            if !text.is_null()
                && (argument.is_null() || contains(argument, name))
                && !*input.interrupted
                && !h.filter(text)
            {
                h.put_string(prefix.cast());
                super::reovim_dis_msg(text, skip, r);
            }
        }
        // Preserve the Native '%' filter for the alternate-name row.
        if (argument.is_null() || contains(argument, b'%')) && !*input.interrupted {
            let mut name = ptr::null_mut();
            if h.alternate_name(&mut name) && !h.filter(name) {
                h.put_string(c"\n  c  \"#   ".as_ptr().cast());
                super::reovim_dis_msg(name, false, r);
            }
        }
        let search = super::retired::last_search_pat();
        if !search.is_null()
            && (argument.is_null() || contains(argument, b'/'))
            && !*input.interrupted
            && !h.filter(search)
        {
            h.put_string(c"\n  c  \"/   ".as_ptr().cast());
            super::reovim_dis_msg(super::retired::last_search_pat(), false, r);
        }
        let expression = *r.expression;
        if !expression.is_null()
            && (argument.is_null() || contains(argument, b'='))
            && !*input.interrupted
            && !h.filter(expression)
        {
            h.put_string(c"\n  c  \"=   ".as_ptr().cast());
            super::reovim_dis_msg(expression, false, r);
        }
        *(&raw mut crate::startup::globals_retired::msg_ext_skip_flush).cast::<bool>() = false;
    }
}

impl ControllerHost {
    #[inline]
    pub(crate) unsafe fn update_top(&self, a0: *mut c_void) {
        unsafe {
            let v = (*(*(*(&raw const crate::input::register::retired::reovim_register_host)
                .cast::<crate::input::register::RegisterHost>())
            .buffers)
                .mouse)
                .viewport;
            crate::cursor::viewport::scroll::reovim_update_topline(a0, (*v).scroll)
        }
    }
}
