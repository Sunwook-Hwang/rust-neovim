//! Prompt submission prepares buffer state before entering reentrant callbacks.
use super::retired::hosts;
use super::*;
use crate::value::ValueMut;
use crate::value::expression::safe_tv;
use core::ffi::CStr;
use reovim_state::typed_refs::{BufferRef, buf, win};

pub type PromptHost = u8;

pub(crate) unsafe fn prompt_get_input(b: *mut u8) -> *mut u8 {
    // SAFETY: Caller passes a valid `buf_T*` on the main thread.
    unsafe {
        if !hosts::bt_prompt(b.cast()) {
            return ptr::null_mut();
        }
        let buf_ref = BufferRef::from_raw_unchecked(b.cast());
        let first = buf_ref.read(buf::PROMPT_START_LINE);
        let last = buf_ref.read(buf::LINES);
        let text = crate::storage::memline::native::ml_get_buf(b.cast(), first);
        let column = buf_ref.read(buf::PROMPT_START_COL);
        let mut bytes = CStr::from_ptr(text.cast()).to_bytes();
        if bytes.len() as i32 >= column {
            bytes = if column >= 0 {
                &bytes[column as usize..]
            } else {
                // Valid native columns use the already known suffix length. Retain the
                // original scan for a negative offset rather than assuming byte ownership.
                CStr::from_ptr(text.offset(column as isize).cast()).to_bytes()
            };
        }
        let mut full = Vec::with_capacity(bytes.len() + 1);
        full.extend_from_slice(bytes);
        // ml_get_buf storage is consumed within each iteration. Native allocation
        // services retain ownership; no line pointer survives the next line lookup.
        for line in first + 1..=last {
            let line_ptr = crate::storage::memline::native::ml_get_buf(b.cast(), line);
            full.push(b'\n');
            full.extend_from_slice(CStr::from_ptr(line_ptr.cast()).to_bytes());
        }
        crate::value::duplicate_bytes(&full)
    }
}

pub(crate) fn prompt_invoke_callback() {
    let Some(mut cb_buf) = crate::value::window::host::curbuf_live_mut() else {
        return;
    };
    let Some(mut cw) = crate::value::window::host::curwin_live_mut() else {
        return;
    };
    let line = cb_buf.as_ref().line_count();
    // SAFETY: `cb_buf` is live on the main thread; `ml_append` and `appended_lines_mark` insert a blank line after `line`.
    let input = unsafe {
        let input = prompt_get_input(cb_buf.as_ptr().cast());
        if input.is_null() {
            return;
        }
        crate::storage::memline::native::ml_append(line, c"".as_ptr().cast_mut().cast(), 0, false);
        crate::storage::change::retired::appended_lines_mark(line, 1);
        input
    };
    let mut cursor = cw.read(win::CURSOR);
    cursor.line = line + 1;
    cursor.col = 0;
    cw.write(win::CURSOR, cursor);
    cb_buf.write(buf::PROMPT_START_LINE, line + 1);
    let mut argv = [
        Value {
            kind: STRING,
            lock: 0,
            data: Payload { string: input },
        },
        userfunc::empty_value(),
    ];
    let mut ret = userfunc::empty_value();
    // SAFETY: `cb_buf` is live; callback field and `entry_u_clearallandblockfree` operate on main-thread `curbuf`.
    unsafe {
        let cb = cb_buf.field_ptr(buf::PROMPT_CALLBACK).cast::<Callback>();
        if (*cb).kind == 0 {
            crate::allocation::xfree(input.cast());
        } else {
            reovim_callback_call(cb, 1, argv.as_mut_ptr(), &mut ret);
            safe_tv::clear_val(&mut argv[0]);
            safe_tv::clear_val(&mut ret);
        }
        crate::storage::undo::retired::entry_u_clearallandblockfree(cb_buf.as_ptr());
    }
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
    let mut argv = userfunc::empty_value();
    let mut ret = userfunc::empty_value();
    // SAFETY: `cb_buf` is live on the main thread; `PROMPT_INTERRUPT` holds an initialized `Callback`.
    let result = unsafe {
        let cb = cb_buf.field_ptr(buf::PROMPT_INTERRUPT).cast::<Callback>();
        if (*cb).kind == 0 {
            return false;
        }
        *crate::value::host::got_int().cast_mut() = false;
        reovim_callback_call(cb, 0, &mut argv, &mut ret)
    };
    safe_tv::clear_val(&mut ret);
    result
}

pub extern "C" fn reovim_prompt_interrupt(_host: *const PromptHost) -> bool {
    invoke_prompt_interrupt()
}

pub(crate) fn reovim_f_prompt_getprompt(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    let b = buffer_builtins::reovim_tv_get_buf_from_arg(&mut args[0]);
    if b.is_null() {
        return;
    }
    // SAFETY: `b` is a live `buf_T*`; `reovim_upcall_l5i_edit_buf_prompt_text` returns a valid NUL-terminated prompt string when `bt_prompt` holds.
    let prompt_bytes = unsafe {
        if !hosts::bt_prompt(b) {
            return;
        }
        let text = crate::upcalls_l5_input::reovim_upcall_l5i_edit_buf_prompt_text(b.cast());
        CStr::from_ptr(text.cast()).to_bytes().to_vec()
    };
    safe_tv::set_string_bytes(ret, &prompt_bytes);
}

pub(crate) fn reovim_f_prompt_getinput(args: &mut [Value], ret: &mut Value) {
    ValueMut::from_value(ret).set_empty_string();
    let b = buffer_builtins::reovim_tv_get_buf_from_arg(&mut args[0]);
    if b.is_null() {
        return;
    }
    // SAFETY: `b` is a live `buf_T*`; `prompt_get_input` returns an owned C string when `bt_prompt` holds.
    let input = unsafe {
        if hosts::bt_prompt(b) {
            prompt_get_input(b.cast())
        } else {
            ptr::null_mut()
        }
    };
    ValueMut::from_value(ret).set_owned_string(input);
}
