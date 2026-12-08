//! Command selection and public value validation call canonical Quickfix owners.
use super::{
    Stack,
    adjacent::{EntryNode, count_valid_entries, count_valid_index},
    buffer, control, lifecycle, properties, retired,
};
use crate::{
    safe_facade::{TypvalKind, TypvalMut, TypvalRef},
    value::abi_types::Exarg,
    value::{self, Value, window},
};
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, win};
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

fn find_qf_live_window<'a>(s: *const Stack) -> Option<LiveWindow<'a>> {
    window::host::windows_live_iter().find(|w| properties::reovim_qf_is_window(w.as_ptr(), s) != 0)
}

fn format_invalid_action_msg(act: &[u8]) -> Option<std::ffi::CString> {
    let mut msg = Vec::with_capacity(25 + act.len());
    msg.extend_from_slice(b"E927: Invalid action: '");
    msg.extend_from_slice(act);
    msg.push(b'\'');
    std::ffi::CString::new(msg).ok()
}

pub(crate) fn reovim_qf_command_stack(e: *const Exarg, print: bool) -> *mut Stack {
    let mut s = retired::global_stack_ptr();
    assert!(!s.is_null());
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    let is_loc = unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) };
    if is_loc {
        let w = retired::current_win();
        s = if properties::ll_window(w) {
            retired::win_ll_ref(w)
        } else {
            retired::win_ll(w)
        };
        if s.is_null() {
            if print {
                emit_error(QfCommandError::NoLoclist);
            }
            return ptr::null_mut();
        }
    }
    s
}

fn stack_ref(e: *const Exarg, print: bool) -> Option<&'static Stack> {
    retired::stack_ref(reovim_qf_command_stack(e, print))
}

fn exarg_cmdidx(e: *const Exarg) -> i32 {
    // SAFETY: Caller passes a live `exarg_T*` on the editor main thread.
    unsafe { (*e).cmdidx }
}

pub(crate) fn reovim_qf_command_allocate(e: *const Exarg, w: *mut *mut c_void) -> *mut Stack {
    // SAFETY: `e` is a live `exarg_T*` and `w` is a valid out-pointer on the editor main thread.
    unsafe {
        if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) {
            let cur = retired::current_win();
            *w = cur;
            lifecycle::reovim_qf_location(cur)
        } else {
            retired::global_stack_ptr()
        }
    }
}

pub(crate) fn reovim_qf_command_size(e: *const Exarg) -> usize {
    stack_ref(e, false)
        .and_then(Stack::current_slot)
        .map_or(0, |l| l.count as usize)
}

pub(crate) fn reovim_qf_command_valid_size(e: *const Exarg) -> usize {
    let Some(l) = stack_ref(e, false).and_then(Stack::current_slot) else {
        return 0;
    };
    let first = EntryNode::list_nodes(l).first;
    let cmdidx = exarg_cmdidx(e);
    let by_file = !(cmdidx == IDS[0] || cmdidx == IDS[1]);
    count_valid_entries(first, l.count, by_file, retired::got_int)
}

pub(crate) fn reovim_qf_command_index(e: *const Exarg) -> usize {
    let Some(l) = stack_ref(e, false).and_then(Stack::current_slot) else {
        return 0;
    };
    assert!(l.index >= 0);
    l.index as usize
}

pub(crate) fn reovim_qf_command_valid_index(e: *const Exarg) -> i32 {
    let Some(l) = stack_ref(e, false).and_then(Stack::current_slot) else {
        return 1;
    };
    if !l.is_valid() {
        return 1;
    }
    assert!(l.index >= 0);
    let first = EntryNode::list_nodes(l).first;
    let cmdidx = exarg_cmdidx(e);
    let by_file = cmdidx == IDS[2] || cmdidx == IDS[3];
    count_valid_index(first, l.index as usize, by_file)
}

fn get(quick: bool, w: *mut c_void, what: *const Value, ret: *mut Value) {
    // SAFETY: `what` and `ret` are valid `typval_T*` on the editor main thread.
    unsafe {
        let what_ref = TypvalRef::from_ref(&*what);
        if what_ref.is_unknown() {
            let list = value::reovim_tv_list_alloc_ret(ret, -3);
            if quick || !w.is_null() {
                properties::reovim_qf_export_errors(ptr::null_mut(), w, -1, 0, list);
            }
        } else {
            value::reovim_tv_dict_alloc_ret(ret);
            if quick || !w.is_null() {
                if what_ref.kind() == TypvalKind::Dict {
                    if let Some(d) = what_ref.as_dict_ptr() {
                        properties::reovim_qf_query_properties(
                            w,
                            d,
                            TypvalRef::from_ref(&*ret)
                                .as_dict_ptr()
                                .unwrap_or(ptr::null_mut()),
                        );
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
        let w = window::reovim_find_win_by_nr_or_id(args);
        get(false, w, args.add(1), ret);
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub(crate) fn reovim_qf_command_get_quick(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `getqflist` builtin ABI.
    get(true, ptr::null_mut(), args, ret)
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
            *retired::p_qftf_ptr(),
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
/// Formats a quickfix command title (`:<cmd>`) into `out` with trailing NUL,
/// returning the number of non-NUL bytes written.
pub(crate) fn format_qf_title(cmd: &[u8], out: &mut [u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    if out.len() == 1 {
        out[0] = 0;
        return 0;
    }
    out[0] = b':';
    let copy_len = cmd.len().min(out.len() - 2);
    out[1..1 + copy_len].copy_from_slice(&cmd[..copy_len]);
    let total = 1 + copy_len;
    out[total] = 0;
    total
}

pub(crate) fn reovim_qf_command_title(cmd: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated command string; `reovim_qf_command_title_buffer`
    // is an editor-thread static buffer of `IOSIZE` bytes.
    unsafe {
        let buf = retired::command_title_buffer_ptr();
        let out = core::slice::from_raw_parts_mut(buf, retired::IOSIZE);
        let cmd_bytes = core::ffi::CStr::from_ptr(cmd.cast()).to_bytes();
        format_qf_title(cmd_bytes, out);
        buf
    }
}

pub(crate) fn reovim_qf_command_bottom(e: *mut Exarg) {
    let s = reovim_qf_command_stack(e, true);
    if s.is_null() {
        return;
    }
    if let Some(w) = find_qf_live_window(s)
        && let Some(b) = w.buffer()
    {
        let n = b.line_count();
        if w.read(win::CURSOR).line != n {
            buffer::reovim_qf_buffer_goto(w.as_ptr(), n);
        }
    }
}

pub(crate) fn reovim_qf_command_close(e: *mut Exarg) {
    let s = reovim_qf_command_stack(e, false);
    if s.is_null() {
        return;
    }
    if let Some(w) = find_qf_live_window(s) {
        // SAFETY: `w` is a live main-thread `win_T*`.
        unsafe { window::reovim_win_close(w.as_ptr(), false, false) };
    }
}

pub(crate) fn reovim_qf_command_window(e: *mut Exarg) {
    let Some(s) = stack_ref(e, true) else {
        return;
    };
    let l = s.current_slot();
    let w = properties::reovim_qf_find_window(s);
    if s.is_empty() || !l.is_some_and(super::List::is_valid) {
        if !w.is_null() {
            reovim_qf_command_close(e);
        }
    } else if w.is_null() {
        super::open::reovim_qf_open_native(e);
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
    fn format_qf_title_prefixes_colon_and_respects_bounds() {
        let mut buf = [0xAAu8; 16];
        let len = format_qf_title(b"make", &mut buf);
        assert_eq!(len, 5);
        assert_eq!(&buf[..5], b":make");
        assert_eq!(buf[5], 0);

        let empty_len = format_qf_title(b"", &mut buf);
        assert_eq!(empty_len, 1);
        assert_eq!(&buf[..2], b":\0");

        let mut small = [0xAAu8; 4];
        let trunc = format_qf_title(b"vimgrep", &mut small);
        assert_eq!(trunc, 3);
        assert_eq!(&small[..4], b":vi\0");

        let mut one = [0xAAu8; 1];
        assert_eq!(format_qf_title(b"x", &mut one), 0);
        assert_eq!(one[0], 0);

        let mut zero: [u8; 0] = [];
        assert_eq!(format_qf_title(b"x", &mut zero), 0);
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
