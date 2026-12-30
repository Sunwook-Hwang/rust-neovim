//! Prompt and immediate-keystroke controllers compose Rust input and command-line kernels.
use super::{buffer, os};
use crate::allocation::{self};

use core::{
    ffi::{CStr, c_void},
    ptr,
};
mod keystroke;
pub(crate) mod retired;
use keystroke::{Keystroke, KeystrokeBuffer};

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

/// Asks `question` until the user types y or n; an interrupt or `<Esc>` is a no.
pub fn reovim_ask_yesno(question: &CStr) -> i32 {
    const CHOICE: &[u8] = b" (y/n)?";
    let saved = reovim_base::live_state::mode_state();
    reovim_base::editor_globals::adjust_no_wait_return(1);
    let mut prompt = [question.to_bytes(), CHOICE].concat();
    prompt.truncate(crate::input::IO_CAPACITY - 1);
    let prompt = std::ffi::CString::new(prompt).unwrap_or_default();
    let mut answer = 32;
    while !matches!(answer, 121 | 110) {
        answer = prompt_for_input(Some(&prompt), HLF_R, true, None);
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
    reovim_base::live_state::replace_mode_state(saved);
    set_mouse();
    answer
}
/// `get_keystroke()`: the next key of the user, without mappings, or that of an event in `events`.
/// Exported for plugin `ffi.cdef` callers (nvim-fFHighlight).
#[unsafe(export_name = "get_keystroke")]
pub extern "C" fn reovim_get_keystroke(events: Option<crate::event::multiqueue::Queue>) -> i32 {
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
        let count = buffer::host::read_input(&mut read[..maximum], wait, 0, events, None);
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
/// Asks for a number, or for one key; without a prompt the usual one for a number is shown.
/// `mouse_used` is set when the answer was a click.
pub fn prompt_for_input(
    prompt: Option<&CStr>,
    highlight: i32,
    one_key: bool,
    mouse_used: Option<&mut bool>,
) -> i32 {
    let saved = crate::message::keep_msg();
    let prompt = prompt.unwrap_or(if mouse_used.is_none() {
        c"Type number and <Enter> (q or empty cancels): "
    } else {
        c"Type number and <Enter> or click with the mouse (q or empty cancels): "
    });
    reovim_base::editor_globals::set_cmdline_row(reovim_base::editor_globals::msg_row());
    flush();
    let keys_as_typed = reovim_base::live_state::UnmappedKeys::enter();
    let response = crate::completion::reovim_getcmdline_prompt(
        -1,
        Some(prompt),
        highlight,
        EXPAND_NOTHING,
        None,
        crate::input::empty_callback(),
        reovim_base::expand::PromptKeys {
            one_key,
            mouse_used,
        },
    );
    drop(keys_as_typed);
    let result = match response {
        None if one_key => 27,
        None => 0,
        Some(key) if one_key => i32::from(key.to_bytes_with_nul()[0] as i8),
        Some(number) => reovim_base::text::atoi(number.to_bytes()),
    };
    if let Some(saved) = saved {
        crate::message::set_keep_msg_cstr(&saved, reovim_base::editor_globals::keep_msg_hl_id());
    }
    result
}
