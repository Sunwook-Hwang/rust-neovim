//! Command selection and public value validation call canonical Quickfix owners.
use super::{
    Stack,
    adjacent::{EntryNode, count_valid_entries, count_valid_index},
    buffer, control, lifecycle, properties, retired,
};
use crate::{
    value::abi_types::Exarg,
    value::{self, Value, window},
};
use core::{ffi::c_void, ptr};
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

unsafe fn emit_error(err: QfCommandError) {
    // SAFETY: `err.message()` is a static NUL-terminated error string.
    unsafe {
        crate::message::emsg(err.message().as_ptr().cast());
    }
}

use crate::options::field;

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_stack(e: *const Exarg, print: bool) -> *mut Stack {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) {
            let w = *crate::value::window::host::current_win();
            s = *field(
                w,
                if properties::ll_window(w) {
                    crate::quickfix::OFF_WIN_LL_REF
                } else {
                    crate::quickfix::OFF_WIN_LL
                },
            );
            if s.is_null() {
                if print {
                    emit_error(QfCommandError::NoLoclist);
                }
                return ptr::null_mut();
            }
        }
        s
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_allocate(
    e: *const Exarg,
    w: *mut *mut c_void,
) -> *mut Stack {
    // SAFETY: `e` and `w` are valid main-thread pointers.
    unsafe {
        let mut s = *super::global();
        if crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_is_loclist((*e).cmdidx) {
            s = lifecycle::reovim_qf_location(*crate::value::window::host::current_win());
            *w = *crate::value::window::host::current_win();
        }
        s
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_size(e: *const Exarg) -> usize {
    // SAFETY: Caller passes a valid `Exarg`; `reovim_qf_command_stack()` returns null or a live `Stack`.
    unsafe {
        let s = reovim_qf_command_stack(e, false);
        if s.is_null() {
            0
        } else {
            (*s).current_slot().map_or(0, |l| l.count as usize)
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_valid_size(e: *const Exarg) -> usize {
    // SAFETY: Caller passes a valid `Exarg`; quickfix list and `got_int` are live on the main thread.
    unsafe {
        let s = reovim_qf_command_stack(e, false);
        if s.is_null() {
            return 0;
        }
        let Some(l) = (*s).current_slot() else {
            return 0;
        };
        let first = EntryNode::list_nodes(l).first;
        let by_file = !((*e).cmdidx == IDS[0] || (*e).cmdidx == IDS[1]);
        count_valid_entries(first, l.count, by_file, || *retired::got_int_ptr())
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_index(e: *const Exarg) -> usize {
    // SAFETY: Caller passes a valid `Exarg`; `reovim_qf_command_stack()` returns null or a live `Stack`.
    unsafe {
        let s = reovim_qf_command_stack(e, false);
        if s.is_null() {
            return 0;
        }
        let Some(l) = (*s).current_slot() else {
            return 0;
        };
        assert!(l.index >= 0);
        l.index as usize
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_valid_index(e: *const Exarg) -> i32 {
    // SAFETY: Caller passes a valid `Exarg`; quickfix list is live on the main thread.
    unsafe {
        let s = reovim_qf_command_stack(e, false);
        if s.is_null() {
            return 1;
        }
        let Some(l) = (*s).current_slot() else {
            return 1;
        };
        if !l.is_valid() {
            return 1;
        }
        assert!(l.index >= 0);
        let first = EntryNode::list_nodes(l).first;
        let by_file = (*e).cmdidx == IDS[2] || (*e).cmdidx == IDS[3];
        count_valid_index(first, l.index as usize, by_file)
    }
}

unsafe fn get(quick: bool, w: *mut c_void, what: *const Value, ret: *mut Value) {
    // SAFETY: `what` and `ret` are valid `typval_T*` on the editor main thread.
    unsafe {
        if (*what).kind == 0 {
            let list = value::reovim_tv_list_alloc_ret(ret, -3);
            if quick || !w.is_null() {
                properties::reovim_qf_export_errors(ptr::null_mut(), w, -1, 0, list);
            }
        } else {
            value::reovim_tv_dict_alloc_ret(ret);
            if quick || !w.is_null() {
                if (*what).kind == 5 {
                    let d = (*what).data.dict;
                    if !d.is_null() {
                        properties::reovim_qf_query_properties(w, d, (*ret).data.dict);
                    }
                } else {
                    emit_error(QfCommandError::DictRequired);
                }
            }
        }
    }
}

unsafe fn set(w: *mut c_void, args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `setqflist`/`setloclist` builtin ABI.
    unsafe {
        (*ret).data.number = -1;
        if (*args).kind != 4 {
            emit_error(QfCommandError::ListRequired);
            return;
        }
        if *retired::reovim_qf_command_recursive.get() != 0 {
            emit_error(QfCommandError::Recursive);
            return;
        }
        let mut action = b' ';
        let mut title = ptr::null();
        let mut what = ptr::null_mut();
        let a = args.add(1);
        if (*a).kind != 0 {
            if (*a).kind != 2 {
                emit_error(QfCommandError::StringRequired);
                return;
            }
            let act = retired::tv_get_string_chk(a);
            let act_bytes = if act.is_null() {
                &[][..]
            } else {
                core::ffi::CStr::from_ptr(act.cast()).to_bytes()
            };
            if let Some(parsed) = parse_qf_action(act_bytes) {
                action = parsed;
            } else {
                crate::message::semsg_fmt(
                    c"E927: Invalid action: '%s'".as_ptr().cast(),
                    &[crate::message::FormatArg::Str(act)],
                );
                return;
            }
            let q = args.add(2);
            if (*q).kind != 0 {
                if (*q).kind == 2 {
                    title = retired::tv_get_string_chk(q);
                    if title.is_null() {
                        return;
                    }
                } else if (*q).kind == 5 && !(*q).data.dict.is_null() {
                    what = (*q).data.dict;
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
        *retired::reovim_qf_command_recursive.get() += 1;
        if lifecycle::reovim_qf_set_errors(
            w,
            (*args).data.list,
            i32::from(action),
            title.cast_mut(),
            what,
        ) == 1
        {
            (*ret).data.number = 0;
        }
        *retired::reovim_qf_command_recursive.get() -= 1;
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_get_location(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `getloclist` builtin ABI.
    unsafe {
        let w = window::reovim_find_win_by_nr_or_id(args);
        get(false, w, args.add(1), ret);
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_get_quick(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `getqflist` builtin ABI.
    unsafe { get(true, ptr::null_mut(), args, ret) }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_set_location(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `setloclist` builtin ABI.
    unsafe {
        (*ret).data.number = -1;
        let w = window::reovim_find_win_by_nr_or_id(args);
        if !w.is_null() {
            set(w, args.add(1), ret);
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_set_quick(args: *mut Value, ret: *mut Value) {
    // SAFETY: `args` and `ret` follow Neovim `setqflist` builtin ABI.
    unsafe { set(ptr::null_mut(), args, ret) }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_busy() {
    let busy = super::busy_count();
    if busy != 0 {
        let n = i64::from(busy);
        // SAFETY: `semsg_bytes` formats a valid byte slice on the editor main thread.
        unsafe {
            crate::message::semsg_bytes(format!("quickfix_busy not zero on exit: {n}").as_bytes());
        }
        if super::abort_on_internal() {
            std::process::abort();
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_option(_args: *mut c_void) -> *const u8 {
    // SAFETY: `p_qftf` and `qftf_cb` are initialized main-thread statics.
    unsafe {
        if crate::options::reovim_option_set_callback_func(
            *retired::p_qftf_ptr(),
            retired::qftf_cb.get().cast(),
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
pub unsafe extern "C" fn reovim_qf_command_initialize(
    w: *mut c_void,
    file: *const u8,
    format: *mut u8,
    new: i32,
    title: *const u8,
    encoding: *mut u8,
) -> i32 {
    // SAFETY: Caller passes valid main-thread quickfix initialization pointers.
    unsafe {
        let s = if w.is_null() {
            *super::global()
        } else {
            lifecycle::reovim_qf_location(w)
        };
        assert!(!s.is_null());
        control::reovim_qf_initialize(
            s,
            (*s).current,
            file,
            *crate::value::window::host::current_buf(),
            ptr::null_mut(),
            format,
            new != 0,
            0,
            0,
            title,
            encoding,
        )
    }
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

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_title(cmd: *const u8) -> *mut u8 {
    // SAFETY: Caller passes a valid NUL-terminated command string; `reovim_qf_command_title_buffer`
    // is an editor-thread static buffer of `IOSIZE` bytes.
    unsafe {
        let buf = retired::reovim_qf_command_title_buffer.get().cast::<u8>();
        let out = core::slice::from_raw_parts_mut(buf, retired::IOSIZE);
        let cmd_bytes = core::ffi::CStr::from_ptr(cmd.cast()).to_bytes();
        format_qf_title(cmd_bytes, out);
        buf
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_bottom(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        let s = reovim_qf_command_stack(e, true);
        if s.is_null() {
            return;
        }
        let w = properties::reovim_qf_find_window(s);
        if !w.is_null() {
            let b = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::BUFFER);
            let n = (*field::<crate::storage::memline::Lines>(
                b,
                crate::storage::memline::LINES_OFFSET,
            ))
            .count;
            if (*field::<value::mbyte::Position>(w, crate::value::window::host::win_cursor())).line
                != n
            {
                buffer::reovim_qf_buffer_goto(w, n);
            }
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_close(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        let s = reovim_qf_command_stack(e, false);
        if s.is_null() {
            return;
        }
        let w = properties::reovim_qf_find_window(s);
        if !w.is_null() {
            window::reovim_win_close(w, false, false);
        }
    }
}

/// # Safety
/// Native arguments and owner state obey the corresponding Quickfix command contract.
pub unsafe extern "C" fn reovim_qf_command_window(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        let s = reovim_qf_command_stack(e, true);
        if s.is_null() {
            return;
        }
        let l = (*s).current_slot();
        let w = properties::reovim_qf_find_window(s);
        if s.as_ref().is_none_or(super::Stack::is_empty) || !l.is_some_and(super::List::is_valid) {
            if !w.is_null() {
                reovim_qf_command_close(e);
            }
        } else if w.is_null() {
            super::open::reovim_qf_open_native(e);
        }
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
}
