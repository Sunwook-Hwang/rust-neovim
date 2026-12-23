//! `:redir => {lvalue}`: the output that goes to a variable.
use super::lvalue::{LValue, LvalueError, OwnedValue, Purpose, get_lval};
use super::*;
use core::ffi::CStr;
use std::cell::RefCell;
use std::ffi::CString;

struct Redirection {
    /// The lvalue as the command spelled it. It is resolved again at the end: the output is
    /// assigned to what it names then.
    target: CString,
    output: Vec<u8>,
}

std::thread_local! {
    static ACTIVE: RefCell<Option<Redirection>> = const { RefCell::new(None) };
}

/// Starts to redirect to `target`, which is assigned an empty String first unless `append`.
/// False, with the error reported, when it cannot be assigned.
pub(super) fn start(target: &CStr, append: bool) -> bool {
    if !is_name_start_char(i32::from(target.to_bytes_with_nul()[0] as i8)) {
        safe_tv::emit_error(c"E474: Invalid argument");
        return false;
    }
    let target = target.to_owned();
    let mut cursor = Cursor::new(&target);
    let lv = match get_lval(&mut cursor, Purpose::Find, 0, 2) {
        Ok(lv) if cursor.peek() == 0 => lv,
        Ok(_) | Err(LvalueError::NameExpansion) if cursor.peek() != 0 => {
            safe_tv::emit_string_error(reovim_base::errors::E_TRAILING_ARG, cursor.rest());
            return false;
        }
        _ => {
            safe_tv::emit_string_error(reovim_base::errors::E_INVARG2, &target);
            return false;
        }
    };
    let before = reovim_base::editor_globals::called_emsg();
    reovim_base::editor_globals::set_did_emsg(0);
    assign(&lv, b"", if append { c"." } else { c"=" });
    drop(lv);
    if reovim_base::editor_globals::called_emsg() > before {
        return false;
    }
    let output = Vec::new();
    ACTIVE.set(Some(Redirection { target, output }));
    true
}

pub(super) fn append(bytes: &[u8]) {
    ACTIVE.with_borrow_mut(|active| {
        if let Some(active) = active {
            active.output.extend_from_slice(bytes);
        }
    });
}

/// Ends the redirection and appends the output to its target.
pub(super) fn stop() {
    // Taken out first: assigning can run a dictionary watcher, which can write messages.
    let Some(Redirection { target, output }) = ACTIVE.take() else {
        return;
    };
    if let Ok(lv) = get_lval(&mut Cursor::new(&target), Purpose::Find, 0, 2) {
        assign(&lv, &output, c".");
    }
}

fn assign(lv: &LValue<'_>, text: &[u8], op: &CStr) {
    let text = text.split(|&byte| byte == 0).next().unwrap_or_default();
    let mut value = OwnedValue::empty();
    safe_tv::set_string_bytes(value.as_mut(), text);
    // SAFETY: both callers resolved `lv` just before.
    unsafe { lv.assign(value.as_mut(), false, false, Some(op)) };
}
