//! Prompt submission prepares buffer state before entering reentrant callbacks.
use super::retired::hosts;
use super::*;
use reovim_state::typed_refs::{BufferRef, WindowRef, buf, win};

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
        let mut text = crate::storage::memline::native::ml_get_buf(b.cast(), first);
        let column = buf_ref.read(buf::PROMPT_START_COL);
        let mut used = garray::string_len(text);
        if used as i32 >= column {
            text = text.offset(column as isize);
            // Valid native columns use the already known suffix length. Retain the
            // original scan for a negative offset rather than assuming byte ownership.
            used = if column >= 0 {
                used - column as usize
            } else {
                garray::string_len(text)
            };
        }
        let mut capacity = used + 1;
        let mut full = crate::allocation::xmalloc(capacity).cast::<u8>();
        ptr::copy_nonoverlapping(text, full, used + 1);
        // ml_get_buf storage is consumed within each iteration. Native allocation
        // services retain ownership; no line pointer survives the next line lookup.
        for line in first + 1..=last {
            let text = crate::storage::memline::native::ml_get_buf(b.cast(), line);
            let length = garray::string_len(text);
            let required = used + length + 2;
            if required > capacity {
                capacity = required.max(capacity.saturating_mul(2));
                full = reovim_base::array_host::realloc(full.cast(), capacity).cast();
            }
            *full.add(used) = b'\n';
            ptr::copy_nonoverlapping(text, full.add(used + 1), length + 1);
            used += length + 1;
        }
        full
    }
}

pub(crate) fn prompt_invoke_callback() {
    // SAFETY: Operates on live `curbuf`/`curwin` on the editor main thread.
    unsafe {
        let curbuf = hosts::curbuf();
        let curwin = hosts::curwin();
        let buf_ref = BufferRef::from_raw_unchecked(curbuf);
        let line = buf_ref.read(buf::LINES);
        let input = prompt_get_input(curbuf.cast());
        if input.is_null() {
            return;
        }
        crate::storage::memline::native::ml_append(line, c"".as_ptr().cast_mut().cast(), 0, false);
        crate::storage::change::retired::appended_lines_mark(line, 1);
        let cursor = WindowRef::from_raw_unchecked(curwin).field(win::CURSOR);
        (*cursor).line = line + 1;
        (*cursor).col = 0;
        buf_ref.write(buf::PROMPT_START_LINE, line + 1);
        let cb = buf_ref.field(buf::PROMPT_CALLBACK).cast::<Callback>();
        if (*cb).kind == 0 {
            crate::allocation::xfree(input.cast());
        } else {
            let mut argv = [
                Value {
                    kind: STRING,
                    lock: 0,
                    data: Payload { string: input },
                },
                userfunc::empty_value(),
            ];
            let mut ret = userfunc::empty_value();
            reovim_callback_call(cb, 1, argv.as_mut_ptr(), &mut ret);
            crate::value::typval_retired::entry_tv_clear(&mut argv[0]);
            crate::value::typval_retired::entry_tv_clear(&mut ret);
        }
        crate::storage::undo::retired::entry_u_clearallandblockfree(curbuf);
        buf_ref.write(buf::PROMPT_START_LINE, buf_ref.read(buf::LINES));
        buf_ref.write(buf::PROMPT_APPEND, true);
    }
}

pub extern "C" fn reovim_prompt_submit(_host: *const PromptHost) {
    prompt_invoke_callback();
}

pub(crate) fn invoke_prompt_interrupt() -> bool {
    // SAFETY: Operates on live `curbuf` on the editor main thread.
    unsafe {
        let curbuf = hosts::curbuf();
        let cb = BufferRef::from_raw_unchecked(curbuf)
            .field(buf::PROMPT_INTERRUPT)
            .cast::<Callback>();
        if (*cb).kind == 0 {
            return false;
        }
        let mut argv = userfunc::empty_value();
        let mut ret = userfunc::empty_value();
        *crate::value::host::got_int().cast_mut() = false;
        let result = reovim_callback_call(cb, 0, &mut argv, &mut ret);
        crate::value::typval_retired::entry_tv_clear(&mut ret);
        result
    }
}

pub extern "C" fn reovim_prompt_interrupt(_host: *const PromptHost) -> bool {
    invoke_prompt_interrupt()
}

pub(crate) fn reovim_f_prompt_getprompt(args: &mut [Value], ret: &mut Value) {
    ret.kind = STRING;
    ret.data.string = ptr::null_mut();
    let b = buffer_builtins::reovim_tv_get_buf_from_arg(&mut args[0]);
    // SAFETY: L5 input upcall and `bt_prompt` run on the editor main thread.
    unsafe {
        if b.is_null() || !hosts::bt_prompt(b) {
            return;
        }
        let text = crate::upcalls_l5_input::reovim_upcall_l5i_edit_buf_prompt_text(b.cast());
        let size = garray::string_len(text) + 1;
        let copy = crate::allocation::xmalloc(size).cast::<u8>();
        ptr::copy_nonoverlapping(text, copy, size);
        ret.data.string = copy;
    }
}

pub(crate) fn reovim_f_prompt_getinput(args: &mut [Value], ret: &mut Value) {
    ret.kind = STRING;
    ret.data.string = ptr::null_mut();
    let b = buffer_builtins::reovim_tv_get_buf_from_arg(&mut args[0]);
    // SAFETY: `bt_prompt` and `prompt_get_input` run on the editor main thread.
    unsafe {
        if b.is_null() || !hosts::bt_prompt(b) {
            return;
        }
        ret.data.string = prompt_get_input(b.cast());
    }
}
