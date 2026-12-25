//! Command selection and public value validation call canonical Quickfix owners.
use super::{
    List, Stack, StackHandle,
    adjacent::{EntryNode, count_valid_entries, count_valid_index},
    buffer, control, lifecycle, properties, retired,
};
use crate::{
    ex_command::ExCommand,
    safe_facade::{TypvalKind, TypvalMut, TypvalRef},
    value::{self, Value, window},
};
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, win};
use std::ffi::CString;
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

/// The stack an Ex command works on: the location stack of the current window for `:l...`, else the
/// quickfix stack. `None` when the window has no location stack, which `report` tells the user.
pub(super) fn selected_stack(cmdidx: i32, report: bool) -> Option<StackHandle> {
    if !crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist(cmdidx) {
        return StackHandle::new(retired::global_stack_ptr());
    }
    let stack = window::host::curwin_live()
        .map(properties::window_stack)
        .and_then(StackHandle::new);
    if stack.is_none() && report {
        emit_error(QfCommandError::NoLoclist);
    }
    stack
}

/// The stack an Ex command fills and, for `:l...`, the window that owns it. A window without a
/// location stack gets one.
pub(super) fn allocated_stack(cmdidx: i32) -> (*mut Stack, *mut c_void) {
    if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist(cmdidx) {
        let window = retired::current_win();
        (lifecycle::reovim_qf_location(window), window)
    } else {
        (retired::global_stack_ptr(), ptr::null_mut())
    }
}

/// Reads the current list of the stack that command `cmdidx` works on.
fn current_list<R>(cmdidx: i32, read: impl FnOnce(&List) -> R) -> Option<R> {
    selected_stack(cmdidx, false)?.with(|stack| stack.current_slot().map(read))
}

pub(crate) fn reovim_qf_command_size(cmdidx: i32) -> usize {
    current_list(cmdidx, |l| l.count as usize).unwrap_or(0)
}

pub(crate) fn reovim_qf_command_valid_size(cmdidx: i32) -> usize {
    let by_file = !(cmdidx == IDS[0] || cmdidx == IDS[1]);
    current_list(cmdidx, |l| {
        count_valid_entries(
            EntryNode::list_nodes(l).first,
            l.count,
            by_file,
            reovim_base::editor_globals::got_int,
        )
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
        count_valid_index(EntryNode::list_nodes(l).first, l.index as usize, by_file)
    })
    .unwrap_or(1)
}

fn get(quick: bool, w: Option<LiveWindow<'_>>, what: *const Value, ret: *mut Value) {
    // SAFETY: `what` and `ret` are valid `typval_T*` on the editor main thread.
    unsafe {
        let what_ref = TypvalRef::from_ref(&*what);
        if what_ref.is_unknown() {
            let list = value::reovim_tv_list_alloc_ret(ret, -3);
            if (quick || w.is_some())
                && let Some(handle) = StackHandle::new(properties::stack_for_window(w))
            {
                handle.with(|stack| {
                    properties::reovim_qf_export_errors(stack, -1, 0, list);
                });
            }
        } else {
            value::reovim_tv_dict_alloc_ret(ret);
            if quick || w.is_some() {
                if what_ref.kind() == TypvalKind::Dict {
                    if let Some(d) = what_ref.as_dict_ptr()
                        && let Some(what_dict) = crate::safe_facade::DictRef::from_ptr(d)
                        && let Some(mut out_dict) = TypvalRef::from_ref(&*ret)
                            .as_dict_ptr()
                            .and_then(|p| crate::safe_facade::DictMut::from_mut_ptr(p))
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

fn set(w: *mut c_void, args: *mut Value, ret: *mut Value) {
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
            title = if w.is_null() {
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
        let w = window::reovim_find_win_by_nr_or_id(args);
        if !w.is_null() {
            set(w, args.add(1), ret);
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub(crate) fn reovim_qf_command_set_quick(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `setqflist` builtin ABI.
    set(ptr::null_mut(), args, ret)
}

/// Asserts that `quickfix_busy` returned to zero on exit.
pub extern "C" fn reovim_qf_command_busy() {
    let busy = super::busy_count();
    if busy != 0 {
        let n = i64::from(busy);
        if let Ok(msg) = std::ffi::CString::new(format!("quickfix_busy not zero on exit: {n}")) {
            crate::message::emsg_cstr(&msg);
        }
        if super::abort_on_internal() {
            std::process::abort();
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub(crate) fn reovim_qf_command_option(_args: *mut c_void) -> *const u8 {
    // SAFETY: `p_qftf` and `qftf_cb` are initialized main-thread statics.
    unsafe {
        if crate::options::reovim_option_set_callback_func(
            reovim_base::option_values::QUICKFIXTEXTFUNC
                .read()
                .as_ptr()
                .cast_mut()
                .cast(),
            retired::qftf_cb_ptr().cast(),
        ) == 0
        {
            c"E474: Invalid argument".as_ptr().cast()
        } else {
            ptr::null()
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
#[allow(clippy::too_many_arguments)]
pub(crate) fn reovim_qf_command_initialize(
    w: *mut c_void,
    file: *const u8,
    format: *mut u8,
    new: i32,
    title: *const u8,
    encoding: *mut u8,
) -> i32 {
    let s = if w.is_null() {
        retired::global_stack_ptr()
    } else {
        lifecycle::reovim_qf_location(w)
    };
    let current = retired::stack_ref(s)
        .expect("quickfix stack must be non-null")
        .current;
    let curbuf = window::host::curbuf_live().map_or(ptr::null_mut(), LiveBuffer::as_ptr);
    control::reovim_qf_initialize(
        s,
        current,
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
    if let Some(w) = properties::find_window_live(s.as_ptr())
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
    if let Some(w) = properties::find_window_live(s.as_ptr()) {
        // SAFETY: `w` is a live main-thread `win_T*`.
        unsafe { window::reovim_win_close(w.as_ptr(), false, false) };
    }
}

pub fn reovim_qf_command_window(e: &mut ExCommand<'_>) {
    let Some(s) = selected_stack(e.cmdidx, true) else {
        return;
    };
    let shown = properties::find_window_live(s.as_ptr()).is_some();
    let nothing_to_show =
        s.with(|s| s.is_empty() || !s.current_slot().is_some_and(super::List::is_valid));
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
