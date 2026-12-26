//! Command selection and public value validation call canonical Quickfix owners.
use super::stacks;
use super::{
    List, Stack,
    adjacent::{EntryNode, count_valid_entries, count_valid_index},
    buffer, control, lifecycle, properties, retired,
};
use crate::{
    ex_command::ExCommand,
    safe_facade::{TypvalKind, TypvalMut, TypvalRef},
    value::{self, Value, window},
};
use core::{ffi::c_void, ptr};
use reovim_base::arena::WindowId;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, win};
use std::ffi::CString;
use std::rc::Rc;
const IDS: [i32; 4] = [62, 228, 66, 234];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QfCommandError {
    NoLoclist,
    DictRequired,
    ListRequired,
    Recursive,
    StringRequired,
}

impl QfCommandError {
    const fn message(self) -> &'static core::ffi::CStr {
        match self {
            Self::NoLoclist => c"E776: No location list",
            Self::DictRequired => c"E715: Dictionary required",
            Self::ListRequired => c"E714: List required",
            Self::Recursive => c"E952: Autocommand caused recursive behavior",
            Self::StringRequired => c"E928: String required",
        }
    }
}

/// Pure Safe Rust validator for `setqflist()` / `setloclist()` action strings (`"a"`, `"r"`, `"u"`, `" "`, `"f"`).
#[inline]
pub(crate) fn parse_qf_action(bytes: &[u8]) -> Option<u8> {
    match bytes {
        [b @ (b'a' | b'r' | b'u' | b' ' | b'f')] => Some(*b),
        _ => None,
    }
}

fn emit_error(err: QfCommandError) {
    crate::message::emsg_cstr(err.message());
}

fn format_invalid_action_msg(act: &[u8]) -> Option<std::ffi::CString> {
    let mut msg = Vec::with_capacity(25 + act.len());
    msg.extend_from_slice(b"E927: Invalid action: '");
    msg.extend_from_slice(act);
    msg.push(b'\'');
    std::ffi::CString::new(msg).ok()
}

/// The stack that a command works on; `report` says that there is none.
pub(super) fn selected_stack(cmdidx: i32, report: bool) -> Option<Rc<Stack>> {
    if !crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist(cmdidx) {
        return Some(stacks::global());
    }
    let stack = window::host::curwin_live().and_then(properties::window_stack);
    if stack.is_none() && report {
        emit_error(QfCommandError::NoLoclist);
    }
    stack
}

/// The stack that a command fills, and the window that it belongs to if it is a location stack.
pub(super) fn allocated_stack(cmdidx: i32) -> (Rc<Stack>, Option<WindowId>) {
    let window = crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist(cmdidx)
        .then(window::host::curwin_id)
        .flatten();
    (stack_to_fill(window), window)
}

/// The stack that a command has filled: none when the window is gone or its stack was freed.
pub(super) fn filled_stack(window: Option<WindowId>) -> Option<Rc<Stack>> {
    match window {
        Some(window) => window.live().and_then(properties::window_stack),
        None => Some(stacks::global()),
    }
}

/// The location stack of `window`, made when it has none, or without a window the global stack.
pub(super) fn stack_to_fill(window: Option<WindowId>) -> Rc<Stack> {
    window.map_or_else(stacks::global, lifecycle::reovim_qf_location)
}

/// Reads the current list of the stack that command `cmdidx` works on.
fn current_list<R>(cmdidx: i32, read: impl FnOnce(&List) -> R) -> Option<R> {
    selected_stack(cmdidx, false)?.with_current(|list| read(list))
}

pub(crate) fn reovim_qf_command_size(cmdidx: i32) -> usize {
    current_list(cmdidx, |l| l.entries().len()).unwrap_or(0)
}

pub(crate) fn reovim_qf_command_valid_size(cmdidx: i32) -> usize {
    let by_file = !(cmdidx == IDS[0] || cmdidx == IDS[1]);
    current_list(cmdidx, |l| {
        count_valid_entries(l.entries(), by_file, reovim_base::editor_globals::got_int)
    })
    .unwrap_or(0)
}

pub(crate) fn reovim_qf_command_index(cmdidx: i32) -> usize {
    current_list(cmdidx, |l| {
        assert!(l.index >= 0);
        l.index as usize
    })
    .unwrap_or(0)
}

pub(crate) fn reovim_qf_command_valid_index(cmdidx: i32) -> i32 {
    let by_file = cmdidx == IDS[2] || cmdidx == IDS[3];
    current_list(cmdidx, |l| {
        if !l.is_valid() {
            return 1;
        }
        assert!(l.index >= 0);
        count_valid_index(l.entries(), l.index as usize, by_file)
    })
    .unwrap_or(1)
}

fn get(quick: bool, w: Option<LiveWindow<'_>>, what: *const Value, ret: *mut Value) {
    // SAFETY: `what` and `ret` are valid `typval_T*` on the editor main thread.
    unsafe {
        let what_ref = TypvalRef::from_ref(&*what);
        if what_ref.is_unknown() {
            let list = (*ret).alloc_list(-3);
            if (quick || w.is_some())
                && let Some(mut list) = list
                && let Some(stack) = properties::stack_for_window(w)
            {
                properties::reovim_qf_export_errors(&stack, -1, 0, &mut list);
            }
        } else {
            let result = (*ret).alloc_dict();
            if quick || w.is_some() {
                if what_ref.kind() == TypvalKind::Dict {
                    if let Some(d) = what_ref.as_dict_ptr()
                        && let Some(what_dict) = crate::safe_facade::DictRef::from_ptr(d)
                        && let Some(mut out_dict) = result
                    {
                        properties::reovim_qf_query_properties(w, what_dict, &mut out_dict);
                    }
                } else {
                    emit_error(QfCommandError::DictRequired);
                }
            }
        }
    }
}

fn set(w: Option<WindowId>, args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `setqflist`/`setloclist` builtin ABI.
    unsafe {
        let mut ret_mut = TypvalMut::from_mut(&mut *ret);
        ret_mut.set_number(-1);
        let arg0 = TypvalRef::from_ref(&*args);
        if arg0.kind() != TypvalKind::List {
            emit_error(QfCommandError::ListRequired);
            return;
        }
        if retired::command_recursive_depth() != 0 {
            emit_error(QfCommandError::Recursive);
            return;
        }
        let mut action = b' ';
        let mut title = ptr::null();
        let mut what = ptr::null_mut();
        let arg1 = TypvalRef::from_ref(&*args.add(1));
        if !arg1.is_unknown() {
            let Some(act_bytes) = arg1.as_str_bytes() else {
                emit_error(QfCommandError::StringRequired);
                return;
            };
            if let Some(parsed) = parse_qf_action(act_bytes) {
                action = parsed;
            } else {
                if let Some(msg) = format_invalid_action_msg(act_bytes) {
                    crate::message::emsg_cstr(&msg);
                }
                return;
            }
            let arg2 = TypvalRef::from_ref(&*args.add(2));
            if !arg2.is_unknown() {
                if arg2.kind() == TypvalKind::String {
                    title = arg2.as_str_ptr().unwrap_or_else(value::host::empty);
                } else if let Some(d) = arg2.as_dict_ptr() {
                    what = d;
                } else {
                    emit_error(QfCommandError::DictRequired);
                    return;
                }
            }
        }
        if title.is_null() {
            title = if w.is_none() {
                c":setqflist()".as_ptr().cast()
            } else {
                c":setloclist()".as_ptr().cast()
            };
        }
        let _recursive_guard = retired::QfCommandRecursiveGuard::enter();
        if lifecycle::reovim_qf_set_errors(
            w,
            arg0.as_list_ptr().unwrap_or(ptr::null_mut()),
            i32::from(action),
            title.cast_mut(),
            what,
        ) == 1
        {
            ret_mut.set_number(0);
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub(crate) fn reovim_qf_command_get_location(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `getloclist` builtin ABI.
    unsafe {
        let w = LiveWindow::from_raw(window::reovim_find_win_by_nr_or_id(args));
        get(false, w, args.add(1), ret);
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub(crate) fn reovim_qf_command_get_quick(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `getqflist` builtin ABI.
    get(true, None, args, ret)
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub(crate) fn reovim_qf_command_set_location(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `setloclist` builtin ABI.
    unsafe {
        TypvalMut::from_mut(&mut *ret).set_number(-1);
        let w = LiveWindow::from_raw(window::reovim_find_win_by_nr_or_id(args));
        if let Some(w) = w.and_then(LiveWindow::id) {
            set(Some(w), args.add(1), ret);
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub(crate) fn reovim_qf_command_set_quick(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `setqflist` builtin ABI.
    set(None, args, ret)
}

/// Asserts that `quickfix_busy` returned to zero on exit.
pub extern "C" fn reovim_qf_command_busy() {
    let busy = stacks::busy();
    if busy != 0 {
        let n = i64::from(busy);
        if let Ok(msg) = std::ffi::CString::new(format!("quickfix_busy not zero on exit: {n}")) {
            crate::message::emsg_cstr(&msg);
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub(crate) fn reovim_qf_command_option(_args: *mut c_void) -> *const u8 {
    use crate::option_callbacks::{CallbackOwner, CallbackUse, set_named};
    let text = reovim_base::option_values::QUICKFIXTEXTFUNC.read();
    if set_named(CallbackOwner::Global, CallbackUse::QuickfixText, &text) {
        ptr::null()
    } else {
        c"E474: Invalid argument".as_ptr().cast()
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
#[allow(clippy::too_many_arguments)]
pub(crate) fn reovim_qf_command_initialize(
    w: Option<WindowId>,
    file: *const u8,
    format: *mut u8,
    new: i32,
    title: *const u8,
    encoding: *mut u8,
) -> i32 {
    let s = stack_to_fill(w);
    let curbuf = window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
    control::reovim_qf_initialize(
        &s,
        s.current.get(),
        file,
        curbuf,
        ptr::null_mut(),
        format,
        new != 0,
        0,
        0,
        title,
        encoding,
    )
}

/// The title of a list made by the command line `line`: `:<line>`, at most `IOSIZE` with its NUL.
/// `:helpgrep` cuts its line at the language, `pat@en`, with a NUL: the title ends there.
/// Reads 'errorfile' into a new quickfix list at startup; negative after an error.
pub(crate) fn read_errorfile() -> i32 {
    let errorfile = reovim_base::option_values::ERRORFILE.read();
    let errorformat = reovim_base::option_values::ERRORFORMAT.read();
    let makeencoding = reovim_base::option_values::MAKEENCODING.read();
    let mut title = [0u8; retired::IOSIZE];
    let message = [b"cfile ", errorfile.to_bytes()].concat();
    crate::message::copy_fixed_message(&mut title, &message);
    reovim_qf_command_initialize(
        None,
        errorfile.as_ptr().cast(),
        errorformat.as_ptr().cast_mut().cast(),
        1,
        title.as_ptr(),
        makeencoding.as_ptr().cast_mut().cast(),
    )
}

pub(super) fn title_of(line: &[u8]) -> CString {
    let end = line
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(line.len());
    let line = &line[..end.min(retired::IOSIZE - 2)];
    let mut title = Vec::with_capacity(line.len() + 2);
    title.push(b':');
    title.extend_from_slice(line);
    CString::new(title).expect("the title is cut at the first NUL")
}

pub fn reovim_qf_command_bottom(e: &mut ExCommand<'_>) {
    let Some(s) = selected_stack(e.cmdidx, true) else {
        return;
    };
    if let Some(w) = properties::find_window(&s)
        && let Some(b) = w.buffer()
    {
        let n = b.line_count();
        if w.read(win::CURSOR).line != n {
            buffer::reovim_qf_buffer_goto(w.as_ptr(), n);
        }
    }
}

pub fn reovim_qf_command_close(e: &mut ExCommand<'_>) {
    let Some(s) = selected_stack(e.cmdidx, false) else {
        return;
    };
    if let Some(w) = properties::find_window(&s) {
        window::frame::win_close(Some(w), false, false);
    }
}

pub fn reovim_qf_command_window(e: &mut ExCommand<'_>) {
    let Some(s) = selected_stack(e.cmdidx, true) else {
        return;
    };
    let shown = properties::find_window(&s).is_some();
    let nothing_to_show = s.is_empty() || !s.with_current(|list| list.is_valid()).unwrap_or(false);
    match (nothing_to_show, shown) {
        (true, true) => reovim_qf_command_close(e),
        (false, false) => super::open::reovim_qf_open(e),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_qf_action_accepts_only_valid_single_byte_actions() {
        for &a in b"aru f" {
            assert_eq!(parse_qf_action(&[a]), Some(a));
        }
        assert_eq!(parse_qf_action(b""), None);
        assert_eq!(parse_qf_action(b"x"), None);
        assert_eq!(parse_qf_action(b"ra"), None);
    }

    #[test]
    fn title_prefixes_a_colon_and_fits_iosize() {
        assert_eq!(title_of(b"make").as_c_str(), c":make");
        assert_eq!(title_of(b"").as_c_str(), c":");
        assert_eq!(title_of(b"helpgrep a\0en").as_c_str(), c":helpgrep a");
        let long = [b'x'; 2 * retired::IOSIZE];
        assert_eq!(title_of(&long).as_bytes_with_nul().len(), retired::IOSIZE);
    }

    #[test]
    fn format_invalid_action_msg_formats_and_rejects_interior_nul() {
        assert_eq!(
            format_invalid_action_msg(b"z").as_deref(),
            Some(c"E927: Invalid action: 'z'")
        );
        assert_eq!(
            format_invalid_action_msg(b"").as_deref(),
            Some(c"E927: Invalid action: ''")
        );
        assert!(format_invalid_action_msg(b"a\0b").is_none());
    }
}
