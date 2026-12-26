//! Prompt and immediate-keystroke controllers compose Rust input and command-line kernels.
use super::{buffer, os};
use crate::allocation::{self};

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
use core::{
    ffi::{CStr, c_void},
    ptr,
};
mod keystroke;
pub(crate) mod retired;
use keystroke::{Keystroke, KeystrokeBuffer};

pub mod prompt_hf {
    use crate::startup::globals_retired as globals;
    #[inline(always)]
    pub(crate) fn translate(text: *const u8) -> *const u8 {
        text
    }
}
#[inline]
pub(crate) fn set_mouse() {
    crate::upcalls_l6_ui::reovim_upcall_l6u_cursor_shape();
    crate::upcalls_l6_ui::reovim_upcall_l6u_check_mouse()
}

pub(crate) use crate::upcalls_l6_ui::reovim_upcall_l6u_flush as flush;
#[inline]
pub(crate) fn external_messages() -> bool {
    crate::upcalls_l6_ui::reovim_upcall_l6u_has(4)
}
pub(crate) use crate::message::reovim_msg_putchar as put_character;

/// `HLF_R` (`hlf_T`).
const HLF_R: i32 = 18;
/// `EXPAND_NOTHING`.
const EXPAND_NOTHING: i32 = 0;

/// # Safety
/// Native global state and prompt services are live; prompt callbacks may reenter.
pub unsafe extern "C" fn reovim_ask_yesno(question: *const u8) -> i32 {
    unsafe {
        let mode = crate::input::state::state_hf::mode().cast_mut();
        let saved = *mode;
        reovim_base::editor_globals::adjust_no_wait_return(1);
        let format = prompt_hf::translate(c"%s (y/n)?".as_ptr().cast());
        let io_buf = core::slice::from_raw_parts_mut(
            crate::startup::globals_retired::IObuff.get().cast(),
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
        let prompt =
            allocation::reovim_xstrdup(crate::startup::globals_retired::IObuff.get().cast());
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
        reovim_base::editor_globals::set_need_wait_return(
            reovim_base::editor_globals::msg_scrolled() != 0,
        );
        reovim_base::editor_globals::adjust_no_wait_return(-1);
        *mode = saved;
        set_mouse();
        allocation::reovim_xfree(prompt.cast());
        answer
    }
}
/// `get_keystroke()`: the next key of the user, without mappings; `events` is null or a live queue.
pub extern "C" fn reovim_get_keystroke(events: *mut c_void) -> i32 {
    let saved = reovim_base::editor_globals::mapped_ctrl_c();
    reovim_base::editor_globals::set_mod_mask(0);
    reovim_base::editor_globals::set_mapped_ctrl_c(0);
    let mut typed = KeystrokeBuffer::new();
    let mut read = Vec::new();
    let character = loop {
        flush();
        let maximum = typed.make_room();
        // Escaping makes up to three bytes of each, and a NUL follows them.
        read.resize(3 * maximum + 1, 0);
        let wait = if typed.is_empty() { -1 } else { 100 };
        let count = buffer::host::read_input(Some(&mut read[..maximum]), wait, 0, events, None);
        if count > 0 {
            let count = buffer::fix_input_buffer_slice(&mut read, count);
            typed.append(&read[..count as usize]);
        }
        match typed.next(crate::cursor::mouse::reovim_is_mouse_key) {
            Keystroke::Incomplete => {}
            Keystroke::Modifier(mask) => reovim_base::editor_globals::set_mod_mask(mask),
            Keystroke::Key(key) => break key,
        }
    };
    reovim_base::editor_globals::set_mapped_ctrl_c(saved);
    let mut modifiers = reovim_base::editor_globals::mod_mask();
    let merged = reovim_base::key_text::merge_ctrl_modifiers(character, &mut modifiers);
    reovim_base::editor_globals::set_mod_mask(modifiers);
    merged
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
        let saved = crate::message::keep_msg();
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
        reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
        flush();
        let keys_as_typed = reovim_base::live_state::UnmappedKeys::enter();
        let response = crate::completion::reovim_getcmdline_prompt(
            -1,
            (!prompt.is_null()).then(|| CStr::from_ptr(prompt.cast())),
            highlight,
            EXPAND_NOTHING,
            None,
            crate::input::empty_callback(),
            reovim_base::expand::PromptKeys {
                one_key,
                mouse_used: mouse_used.as_mut(),
            },
        );
        drop(keys_as_typed);
        if !response.is_null() {
            result = if one_key {
                *response.cast::<i8>() as i32
            } else {
                reovim_base::text::atoi(core::ffi::CStr::from_ptr(response.cast()).to_bytes())
            };
            allocation::reovim_xfree(response.cast());
        }
        if let Some(saved) = saved {
            crate::message::set_keep_msg_cstr(
                &saved,
                reovim_base::editor_globals::keep_msg_hl_id(),
            );
        }
        result
    }
}

#[cfg(test)]
mod prompt_safe_tests {
    use super::format_single_str_template_into;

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
