//! Allocate, attach and close terminal instances in the selected Neovim buffer.
use super::{
    record::TermData,
    retired::{
        AUGROUP_ALL, EVENT_TERMCLOSE, EVENT_TERMOPEN, K_OPT_VAL_TYPE_STRING, OPT_LOCAL, SHAPE_HOR,
        SHAPE_VER,
    },
    vterm::{
        pen::Color,
        state::{Prop, PropValue},
    },
    *,
};
use crate::{
    allocation::xfree,
    api::{converter::vim_to_object, helpers::api_free_object},
    autocmd::{
        context::{aucmd_prepbuf, aucmd_restbuf},
        dispatch::is_autocmd_blocked,
    },
    decoration::{ApiData, ApiDict, ApiObject},
    event::channel::TerminalOptions as Job,
    event_args::ApiValue,
    highlight_group::name_to_color,
    options::{OptionData, OptionString, OptionValue, ids::K_OPT_BUFTYPE, set_option_value},
    value::{
        Dict, abi_types::AutoCommandSave, event::EventScope,
        expression::evaluator::vars::get_globvar_dict, window::host,
    },
};
use reovim_base::{
    Position,
    buffer_store::BufferNumber,
    editor_globals::exiting,
    typed_refs::{LiveBuffer, LiveBufferMut, buf, win},
};

/// `terminal_alloc`: makes `buffer` a terminal and returns the handle of the new terminal.
pub(super) fn alloc(mut buffer: LiveBufferMut<'_>, job: Job) -> Terminal {
    let height = job.height;
    let term = TermData::register(job, buffer.read(buf::NUMBER));
    buffer.write(buf::TERMINAL, term.handle());
    emulator::setup(&term);
    let (shape, blink) = refresh::with_shape(|entry| {
        let shape = match entry.shape {
            SHAPE_HOR => 2,
            SHAPE_VER => 3,
            _ => 1,
        };
        (shape, entry.blinkon != 0 && entry.blinkoff != 0)
    });
    emulator::with(&term, |vt, host| {
        vt.with_dispatch(host, |st, d| {
            st.set_termprop(Prop::CursorShape, &PropValue::Int(shape), d);
            st.set_termprop(Prop::CursorBlink, &PropValue::Bool(blink), d);
        });
    });
    term.set_invalid(0, i32::from(height));
    cells::delete_all_lines(&buffer);
    term.old_height.set(1);
    term.handle()
}
/// The colour that the variable `key` of the buffer names, or the global one without it.
fn config_color(buffer: LiveBuffer<'_>, key: &[u8]) -> Option<Color> {
    let name = config_string(buffer, key)?;
    let mut index = 0;
    // SAFETY: `name` is the text of an API string, which ends with a NUL and is freed here.
    let rgb = unsafe {
        let rgb = name_to_color(name, &raw mut index);
        xfree(name.cast());
        rgb
    };
    (rgb != -1).then(|| Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
}
fn config_string(buffer: LiveBuffer<'_>, key: &[u8]) -> Option<*mut u8> {
    for dict in [buffer.read(buf::VARS).cast::<Dict>(), get_globvar_dict()] {
        // SAFETY: the variables of a live buffer and the global ones, on the main thread.
        let Some(found) = unsafe { dict.as_mut() }.and_then(|dict| dict.find_value_mut(key)) else {
            continue;
        };
        // Copy strings so nested values and the selected name have independent ownership.
        let value = vim_to_object(found, None, false);
        if let Some(ApiValue::String(text)) = ApiValue::decode(&value) {
            return (!text.data.is_null()).then_some(text.data);
        }
        let kind = value.kind;
        // SAFETY: `value` is a copy of its own, used no more.
        unsafe { api_free_object(value) };
        if kind != 0 {
            break;
        }
    }
    None
}
fn set_locked(number: BufferNumber, change: i32) {
    if let Some(mut buffer) = number.get_mut() {
        buffer.write(buf::LOCKED, buffer.read(buf::LOCKED) + change);
    }
}
/// `terminal_open`: shows the terminal in its buffer and runs TermOpen.
pub(super) fn open(term: &TermData) {
    let number = BufferNumber::from(term.buf_handle.get());
    let Some(mut buffer) = number.get_mut() else {
        return;
    };
    let raw = buffer.as_ptr();
    let mut aco = AutoCommandSave::default();
    // SAFETY: `raw` is this live buffer; `aucmd_restbuf` gets the same state below.
    unsafe { aucmd_prepbuf(&mut aco, raw) };
    if term.scrollback.borrow().is_allocated() {
        cells::reovim_terminal_refresh_scrollback(term, &mut buffer);
    } else {
        debug_assert!(term.invalid_start.get() >= 0);
    }
    cells::reovim_terminal_refresh_screen(term, &mut buffer);
    set_locked(number, 1);
    let terminal = OptionValue {
        kind: K_OPT_VAL_TYPE_STRING,
        data: OptionData {
            string: OptionString {
                data: c"terminal".as_ptr().cast_mut().cast(),
                size: 8,
            },
        },
    };
    // SAFETY: the value is a literal that the callee copies.
    unsafe { set_option_value(K_OPT_BUFTYPE, terminal, OPT_LOCAL) };
    set_locked(number, -1);
    if let Some(buffer) = number.get_mut()
        && let Some(name) = buffer
            .read_cstr(buf::FULL_NAME)
            .map(|name| name.to_bytes().to_vec())
    {
        requests::reovim_terminal_buf_set_term_title(buffer, &name);
    }
    if let Some(mut curwin) = host::curwin_live_mut() {
        curwin.write(win::SCROLLBIND, 0);
        curwin.write(win::CURSORBIND, 0);
        curwin.write(
            win::CURSOR,
            Position {
                line: 1,
                col: 0,
                extra: 0,
            },
        );
    }
    // SAFETY: `raw` is the current buffer since `aucmd_prepbuf`.
    unsafe { crate::autocmd::apply_autocmds(EVENT_TERMOPEN, ptr::null(), ptr::null(), false, raw) };
    // SAFETY: `aucmd_prepbuf` filled `aco`.
    unsafe { aucmd_restbuf(&mut aco) };
    if record::find(term.handle()).is_none() || term.buf_handle.get() == 0 {
        return;
    }
    if !cells::reovim_term_may_alloc_scrollback(term) {
        std::process::abort();
    }
    for index in 0..16u8 {
        let key = format!("terminal_color_{index}");
        if let Some(buffer) = number.get()
            && let Some(color) = config_color(buffer, key.as_bytes())
        {
            emulator::with(term, |vt, _| {
                vt.state.set_palette_color(index.into(), &color)
            });
            let mut set = term.color_set.get();
            set[usize::from(index)] = true;
            term.color_set.set(set);
        }
    }
}
/// Ends the link between the terminal and its buffer, and returns the buffer.
fn detach(term: &TermData) {
    if let Some(mut buffer) = BufferNumber::from(term.buf_handle.take()).get_mut() {
        buffer.write(buf::TERMINAL, ptr::null_mut());
    }
}
/// `terminal_destroy`. False if an autocommand still holds the terminal.
pub(super) fn destroy(term: &TermData) -> bool {
    detach(term);
    if term.is_retained() {
        return false;
    }
    if term.is_dirty() {
        refresh::refresh_silently(term);
        term.unmark_dirty();
    }
    term.unregister();
    true
}
/// `terminal_close`. With `status` -1 the buffer is about to be freed.
pub(super) fn close(term: &TermData, status: i32) {
    if term.destroy.get() {
        return;
    }
    let number = BufferNumber::from(term.buf_handle.get());
    let only_destroy = !term.running();
    if !only_destroy {
        if !exiting() {
            refresh::refresh_silently(term);
        }
        term.closed.set(true);
    }
    let mut pos = number.get().map_or(0, |buffer| buffer.line_count() - 1);
    if status == -1 || exiting() {
        detach(term);
        if !term.is_retained() {
            term.close_job();
        }
    } else if !only_destroy {
        let mut next = host::firstwin_live_mut();
        while let Some(mut win) = next {
            if number.names(win.as_ref().buffer()) {
                win.set_redr_status(true);
            }
            next = win.into_next();
        }
        pos = pos.min(cells::reovim_terminal_row_to_linenr(
            term,
            term.cursor.get().row,
        ));
    }
    if only_destroy || is_autocmd_blocked() {
        return;
    }
    if let Some(buffer) = number.get() {
        report_close(buffer, status, pos);
    }
}
/// Runs TermClose.
fn report_close(buffer: LiveBuffer<'_>, status: i32, pos: i32) {
    let mut event = EventScope::enter();
    event.add_number(b"status", i64::from(status));
    event.set_keys_readonly();
    let mut pair = requests::pair(c"pos", requests::integer(pos.into()));
    let mut data = ApiObject {
        kind: 6,
        data: ApiData {
            dict: ApiDict {
                size: 1,
                capacity: 1,
                items: &raw mut pair,
            },
        },
    };
    // SAFETY: `buffer` is live, and `data` and `pair` live until the autocommands are done.
    unsafe {
        crate::autocmd::apply_autocmds_group(
            EVENT_TERMCLOSE,
            ptr::null(),
            ptr::null(),
            status >= 0,
            AUGROUP_ALL,
            buffer.as_ptr(),
            ptr::null_mut(),
            &raw mut data,
        );
    }
}
