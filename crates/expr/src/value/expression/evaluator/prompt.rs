//! Prompt submission prepares buffer state before entering reentrant callbacks.
use super::*;
use crate::storage::buffer::{BufferTypeKind, buffer_type_live};
use crate::storage::memline::native::with_buf_line;
use crate::value::ValueMut;
use crate::value::expression::{buffer_callback, callback_duplicate, callback_release, safe_tv};
use reovim_state::typed_refs::{BufferTag, FieldOffset, LiveBuffer, buf, win};

pub type PromptHost = u8;

const PROMPT_CALLBACK_FIELD: FieldOffset<BufferTag, Callback> =
    FieldOffset::new(buf::PROMPT_CALLBACK.offset());
const PROMPT_INTERRUPT_FIELD: FieldOffset<BufferTag, Callback> =
    FieldOffset::new(buf::PROMPT_INTERRUPT.offset());

fn prompt_line_tail(line: &[u8], start_col: i32) -> &[u8] {
    usize::try_from(start_col)
        .ok()
        .and_then(|col| line.get(col..))
        .unwrap_or(line)
}

fn prompt_input_bytes(live_buf: LiveBuffer<'_>) -> Option<Vec<u8>> {
    if !buffer_type_live(live_buf, BufferTypeKind::Prompt) {
        return None;
    }
    let first = live_buf.read(buf::PROMPT_START_LINE);
    let last = live_buf.line_count();
    let column = live_buf.read(buf::PROMPT_START_COL);
    let mut full = with_buf_line(live_buf, first, |bytes| {
        let tail = prompt_line_tail(bytes, column);
        let mut out = Vec::with_capacity(tail.len() + 1);
        out.extend_from_slice(tail);
        out
    });
    for line in first.saturating_add(1)..=last {
        with_buf_line(live_buf, line, |line_bytes| {
            full.push(b'\n');
            full.extend_from_slice(line_bytes);
        });
    }
    Some(full)
}

fn prompt_buffer_from_arg<'a>(args: &mut [Value]) -> Option<LiveBuffer<'a>> {
    let arg = args.first_mut()?;
    let live_buf = buffer_builtins::reovim_tv_get_buf_from_arg(arg)?;
    buffer_type_live(live_buf, BufferTypeKind::Prompt).then_some(live_buf)
}

pub(crate) unsafe fn prompt_get_input(b: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes NULL or a live `buf_T*` on the main thread.
    let Some(live_buf) = (unsafe { LiveBuffer::from_raw(b.cast()) }) else {
        return ptr::null_mut();
    };
    prompt_input_bytes(live_buf).map_or(ptr::null_mut(), |bytes| {
        crate::value::duplicate_bytes(&bytes)
    })
}

pub(crate) fn prompt_invoke_callback() {
    let Some(mut cb_buf) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    let Some(mut cw) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let line = cb_buf.as_ref().line_count();
    let Some(input) = prompt_input_bytes(cb_buf.as_ref()) else {
        return;
    };
    // SAFETY: `cb_buf` is live on the main thread; `ml_append` and `appended_lines_mark` insert a blank line after `line`.
    unsafe {
        crate::storage::memline::native::ml_append(line, c"".as_ptr().cast_mut().cast(), 0, false);
        crate::storage::change::retired::appended_lines_mark(line, 1);
    }
    let mut cursor = cw.read(win::CURSOR);
    cursor.line = line + 1;
    cursor.col = 0;
    cw.write(win::CURSOR, cursor);
    cb_buf.write(buf::PROMPT_START_LINE, line + 1);
    // The callback can install another one for this buffer while it runs.
    let mut cb = callback_duplicate(buffer_callback(cb_buf.as_ref(), PROMPT_CALLBACK_FIELD));
    let has_callback = !cb.is_none();
    let mut argv = [userfunc::empty_value(), userfunc::empty_value()];
    let mut ret = userfunc::empty_value();
    if has_callback {
        safe_tv::set_string_bytes(&mut argv[0], &input);
    }
    if has_callback {
        // SAFETY: `cb` is a valid `Callback`, `argv`/`ret` are live `Value`s.
        unsafe { reovim_callback_call(&mut cb, 1, argv.as_mut_ptr(), &mut ret) };
        callback_release(&mut cb);
        safe_tv::clear_val(&mut argv[0]);
        safe_tv::clear_val(&mut ret);
    }
    // The callback can have wiped the prompt buffer out, or entered another one: like nvim, the
    // rest is for the buffer that is the current one now.
    let Some(mut cb_buf) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    crate::storage::undo::clear_undo(&mut cb_buf);
    let lines = cb_buf.as_ref().line_count();
    cb_buf.write(buf::PROMPT_START_LINE, lines);
    cb_buf.write(buf::PROMPT_APPEND, true);
}

pub extern "C" fn reovim_prompt_submit(_host: *const PromptHost) {
    prompt_invoke_callback();
}

pub(crate) fn invoke_prompt_interrupt() -> bool {
    let Some(cb_buf) = crate::value::window::host::curbuf_live() else {
        return false;
    };
    let mut cb = callback_duplicate(buffer_callback(cb_buf, PROMPT_INTERRUPT_FIELD));
    if cb.is_none() {
        return false;
    }
    let mut argv = userfunc::empty_value();
    let mut ret = userfunc::empty_value();
    // SAFETY: `cb` is a valid initialized `Callback` and `got_int`/`argv`/`ret` are live on the main thread.
    let result = unsafe {
        reovim_base::editor_globals::set_got_int(false);
        reovim_callback_call(&mut cb, 0, &mut argv, &mut ret)
    };
    callback_release(&mut cb);
    safe_tv::clear_val(&mut ret);
    result
}

pub extern "C" fn reovim_prompt_interrupt(_host: *const PromptHost) -> bool {
    invoke_prompt_interrupt()
}

pub(crate) fn reovim_f_prompt_getprompt(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    let Some(live_buf) = prompt_buffer_from_arg(args) else {
        return;
    };
    let prompt_bytes = if live_buf.read(buf::PROMPT_TEXT).is_null() {
        b"% "
    } else {
        live_buf.read_cstr_bytes(buf::PROMPT_TEXT)
    };
    safe_tv::set_string_bytes(ret, prompt_bytes);
}

pub(crate) fn reovim_f_prompt_getinput(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    let Some(live_buf) = prompt_buffer_from_arg(args) else {
        return;
    };
    if let Some(input) = prompt_input_bytes(live_buf) {
        safe_tv::set_string_bytes(ret, &input);
    }
}

#[cfg(test)]
mod tests {
    use super::prompt_line_tail;

    #[test]
    fn prompt_line_tail_slices_in_bounds_and_preserves_out_of_bounds() {
        assert_eq!(prompt_line_tail(b"% hello", 2), b"hello");
        assert_eq!(prompt_line_tail(b"% ", 2), b"");
        assert_eq!(prompt_line_tail(b"%", 2), b"%");
        assert_eq!(prompt_line_tail(b"% hello", -1), b"% hello");
    }
}
