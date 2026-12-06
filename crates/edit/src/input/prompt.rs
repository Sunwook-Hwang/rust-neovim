//! Prompt and immediate-keystroke controllers compose Rust input and command-line kernels.
use super::{buffer, os};
use crate::allocation::{self};

/// Pure Safe Rust equivalent of C `atoi` (leading ASCII whitespace, optional sign, base-10 digits).
fn parse_c_atoi(bytes: &[u8]) -> i32 {
    let mut i = 0;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c) {
        i += 1;
    }
    let negative = if i < bytes.len() && bytes[i] == b'-' {
        i += 1;
        true
    } else {
        if i < bytes.len() && bytes[i] == b'+' {
            i += 1;
        }
        false
    };
    let digit_start = i;
    let limit: u64 = if negative {
        (i64::MAX as u64) + 1
    } else {
        i64::MAX as u64
    };
    let mut acc: u64 = 0;
    let mut overflow = false;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        let d = (bytes[i] - b'0') as u64;
        if !overflow {
            match acc.checked_mul(10).and_then(|v| v.checked_add(d)) {
                Some(v) if v <= limit => acc = v,
                _ => overflow = true,
            }
        }
        i += 1;
    }
    if i == digit_start {
        return 0;
    }
    let value = if overflow {
        if negative { i64::MIN } else { i64::MAX }
    } else if negative {
        if acc == (i64::MAX as u64) + 1 {
            i64::MIN
        } else {
            -(acc as i64)
        }
    } else {
        acc as i64
    };
    value as i32
}

/// Pure Safe Rust formatter for a single-`%s` C format template (preserving `translate()` i18n
/// templates, `%%` escapes, and arbitrary non-UTF-8 raw bytes).
fn format_single_str_template_into(out: &mut [u8], template: &[u8], arg: &[u8]) -> usize {
    if out.is_empty() {
        return 0;
    }
    let limit = out.len() - 1;
    let mut pos = 0usize;
    let mut i = 0usize;
    let mut substituted = false;
    while i < template.len() && pos < limit {
        if template[i] == b'%' && i + 1 < template.len() {
            match template[i + 1] {
                b'%' => {
                    out[pos] = b'%';
                    pos += 1;
                    i += 2;
                    continue;
                }
                b's' if !substituted => {
                    substituted = true;
                    let take = arg.len().min(limit - pos);
                    out[pos..pos + take].copy_from_slice(&arg[..take]);
                    pos += take;
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out[pos] = template[i];
        pos += 1;
        i += 1;
    }
    out[pos] = 0;
    pos
}
use core::{ffi::c_void, ptr};
pub(crate) mod retired;

pub mod prompt_hf {
    use crate::startup::globals_retired as globals;
    #[inline(always)]
    pub(crate) fn no_wait() -> *mut i32 {
        globals::no_wait_return.get().cast()
    }
    #[inline(always)]
    pub(crate) fn command_row() -> *mut i32 {
        globals::cmdline_row.get().cast()
    }
    #[inline(always)]
    pub(crate) fn translate(text: *const u8) -> *const u8 {
        text
    }
}
#[inline]
pub(crate) unsafe fn set_mouse() {
    unsafe {
        crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
        crate::upcalls_l6_ui::reovim_upcall_l6u_check_mouse()
    }
}

pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as flush;
#[inline]
pub(crate) unsafe fn external_messages() -> bool {
    unsafe { crate::upcalls_l6_ui::reovim_upcall_l6u_has(4) }
}
pub(crate) use crate::message::reovim_msg_putchar as put_character;
pub(crate) use crate::message::reovim_set_keep_msg as keep;

/// `HLF_R` (`hlf_T`).
const HLF_R: i32 = 18;
/// `EXPAND_NOTHING`.
const EXPAND_NOTHING: i32 = 0;
/// `K_IGNORE` = `TERMCAP2KEY(KS_EXTRA, KE_IGNORE)`.
const K_IGNORE: i32 = -13821;
/// `K_LEFTMOUSE` = `TERMCAP2KEY(KS_EXTRA, KE_LEFTMOUSE)`.
const K_LEFTMOUSE: i32 = -11517;
/// `K_ZERO` = `TERMCAP2KEY(KS_ZERO, KE_FILLER)`.
const K_ZERO: i32 = -22783;

/// # Safety
/// Native global state and prompt services are live; prompt callbacks may reenter.
pub unsafe extern "C" fn reovim_ask_yesno(question: *const u8) -> i32 {
    unsafe {
        let mode = crate::input::state::state_hf::mode().cast_mut();
        let saved = *mode;
        *prompt_hf::no_wait() += 1;
        let format = prompt_hf::translate(c"%s (y/n)?".as_ptr().cast());
        let io_buf = core::slice::from_raw_parts_mut(
            crate::input::input_hf::io_buffer(),
            crate::input::IO_CAPACITY,
        );
        let tmpl = if format.is_null() {
            b"%s (y/n)?"
        } else {
            core::ffi::CStr::from_ptr(format.cast()).to_bytes()
        };
        let q = if question.is_null() {
            &[][..]
        } else {
            core::ffi::CStr::from_ptr(question.cast()).to_bytes()
        };
        let _ = format_single_str_template_into(io_buf, tmpl, q);
        let prompt = allocation::reovim_xstrdup(crate::input::input_hf::io_buffer());
        let mut answer = 32;
        while !matches!(answer, 121 | 110) {
            answer = reovim_prompt_for_input(prompt, HLF_R, true, ptr::null_mut());
            if matches!(answer, 3 | 27) {
                answer = 110;
                if !external_messages() {
                    put_character(answer);
                }
            }
        }
        *crate::startup::globals_retired::need_wait_return
            .get()
            .cast::<bool>() = *crate::message::host::scrolled() != 0;
        *prompt_hf::no_wait() -= 1;
        *mode = saved;
        set_mouse();
        allocation::reovim_xfree(prompt.cast());
        answer
    }
}
/// # Safety
/// Buffer and event services obey Native input_get/fix-input contracts, including its length update order.
pub unsafe extern "C" fn reovim_get_keystroke(events: *mut c_void) -> i32 {
    unsafe {
        let saved = *crate::startup::globals_retired::mapped_ctrl_c
            .get()
            .cast::<i32>();
        reovim_base::editor_globals::set_mod_mask(0);
        *crate::startup::globals_retired::mapped_ctrl_c
            .get()
            .cast::<i32>() = 0;
        let mut bytes = ptr::null_mut::<u8>();
        let mut capacity = 150;
        let mut length = 0;
        let character = loop {
            flush();
            let mut maximum = (capacity - 6 - length) / 3;
            if bytes.is_null() {
                bytes = allocation::reovim_xmalloc(capacity as usize).cast();
            } else if maximum < 10 {
                capacity += 100;
                bytes = allocation::reovim_xrealloc(bytes.cast(), capacity as usize).cast();
                maximum = (capacity - 6 - length) / 3;
            }
            let mut count = os::reovim_input_get(
                bytes.add(length as usize),
                maximum,
                if length == 0 { -1 } else { 100 },
                0,
                events,
            );
            if count > 0 {
                count = buffer::reovim_fix_input_buffer(bytes.add(length as usize), count);
                length += count;
            }
            // Preserve the original controller's second assignment, including partial-input behavior.
            if count > 0 {
                length = count;
            }
            if length == 0 {
                continue;
            }
            let first = *bytes as i32;
            if first == 128 {
                let second = *bytes.add(1);
                let third = *bytes.add(2);
                let key = match second {
                    254 => 128,
                    255 => K_ZERO,
                    _ => -(second as i32 + ((third as i32) << 8)),
                };
                if second == 252
                    || key == K_IGNORE
                    || (crate::cursor::mouse::reovim_is_mouse_key(key) && key != K_LEFTMOUSE)
                {
                    if second == 252 {
                        reovim_base::editor_globals::set_mod_mask(third as i32);
                    }
                    length -= 3;
                    if length > 0 {
                        ptr::copy(bytes.add(3), bytes, length as usize);
                    }
                    continue;
                }
                break key;
            }
            if crate::utf8::lead_length(first as u8) as i32 > length {
                continue;
            }
            *bytes.add(if length >= capacity {
                capacity - 1
            } else {
                length
            } as usize) = 0;
            break crate::utf8::reovim_utf_ptr2char(bytes);
        };
        allocation::reovim_xfree(bytes.cast());
        *crate::startup::globals_retired::mapped_ctrl_c
            .get()
            .cast::<i32>() = saved;
        let mut m = reovim_base::editor_globals::mod_mask();
        let merged = buffer::reovim_merge_modifiers(character, &raw mut m);
        reovim_base::editor_globals::set_mod_mask(m);
        merged
    }
}
/// # Safety
/// Command-line and keep-message storage have Native ownership; callbacks retain Native ordering.
pub unsafe extern "C" fn reovim_prompt_for_input(
    mut prompt: *mut u8,
    highlight: i32,
    one_key: bool,
    mouse_used: *mut bool,
) -> i32 {
    unsafe {
        let mut result = if one_key { 27 } else { 0 };
        let saved = if (*crate::message::host::kept()).is_null() {
            ptr::null_mut()
        } else {
            allocation::reovim_xstrdup(*crate::message::host::kept())
        };
        if prompt.is_null() {
            prompt = prompt_hf::translate(if mouse_used.is_null() {
                c"Type number and <Enter> (q or empty cancels): "
                    .as_ptr()
                    .cast()
            } else {
                c"Type number and <Enter> or click with the mouse (q or empty cancels): "
                    .as_ptr()
                    .cast()
            })
            .cast_mut();
        }
        *prompt_hf::command_row() = *crate::startup::globals_retired::msg_row
            .get()
            .cast_const()
            .cast::<i32>();
        flush();
        *crate::input::buffer::buffer_hf::no_mapping() += 1;
        *crate::input::buffer::buffer_hf::allow_keys() += 1;
        let response = crate::completion::reovim_getcmdline_prompt(
            -1,
            prompt,
            highlight,
            EXPAND_NOTHING,
            ptr::null(),
            core::mem::zeroed(),
            one_key,
            mouse_used,
        );
        *crate::input::buffer::buffer_hf::allow_keys() -= 1;
        *crate::input::buffer::buffer_hf::no_mapping() -= 1;
        if !response.is_null() {
            result = if one_key {
                *response.cast::<i8>() as i32
            } else {
                parse_c_atoi(core::ffi::CStr::from_ptr(response.cast()).to_bytes())
            };
            allocation::reovim_xfree(response.cast());
        }
        if !saved.is_null() {
            keep(saved, *crate::message::host::kept_highlight());
            allocation::reovim_xfree(saved.cast());
        }
        result
    }
}

#[cfg(test)]
mod prompt_safe_tests {
    use super::{format_single_str_template_into, parse_c_atoi};

    #[test]
    fn parse_c_atoi_matches_c_semantics() {
        assert_eq!(parse_c_atoi(b"0"), 0);
        assert_eq!(parse_c_atoi(b"  42px"), 42);
        assert_eq!(parse_c_atoi(b"\t-17"), -17);
        assert_eq!(parse_c_atoi(b"+9"), 9);
        assert_eq!(parse_c_atoi(b"   "), 0);
        assert_eq!(parse_c_atoi(b"abc"), 0);
    }

    #[test]
    fn formats_translated_yesno_template_preserving_raw_bytes_and_truncating() {
        let mut buf = [0xAAu8; 64];
        let n = format_single_str_template_into(&mut buf, b"%s (y/n)?", b"Save \xff.txt");
        assert_eq!(&buf[..n], b"Save \xff.txt (y/n)?");
        assert_eq!(buf[n], 0);

        let n2 = format_single_str_template_into(&mut buf, b"100%% %s?", b"ok");
        assert_eq!(&buf[..n2], b"100% ok?");
        assert_eq!(buf[n2], 0);

        let mut tiny = [0xAAu8; 6];
        let n3 = format_single_str_template_into(&mut tiny, b"%s (y/n)?", b"abcdef");
        assert_eq!(n3, 5);
        assert_eq!(&tiny[..6], b"abcde\0");
    }
}
