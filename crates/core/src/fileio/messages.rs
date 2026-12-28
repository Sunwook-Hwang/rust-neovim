//! The message about reading or writing a file.
use super::retired::msg_listdo_overwrite;
use crate::message::{
    file::{IOSIZE, append_cstr_bytes, quoted},
    reovim_msg_check_for_delay, reovim_msg_clr_eos, reovim_msg_putchar, reovim_msg_start,
};
use core::ffi::CStr;
use reovim_base::typed_refs::LiveBuffer;

pub(super) fn message(buf: Option<LiveBuffer<'_>>, name: Option<&CStr>, text: &CStr) {
    let prev = reovim_base::editor_globals::msg_col();
    if reovim_base::editor_globals::msg_silent() != 0 {
        return;
    }
    let mut shown = quoted(buf, name, IOSIZE - 100);
    append_cstr_bytes(&mut shown, text.to_bytes());
    let scroll = reovim_base::editor_globals::msg_scroll();
    if reovim_base::option_values::shortmess(b'O')
        && msg_listdo_overwrite() == 0
        && !reovim_base::editor_globals::exiting()
        && reovim_base::option_values::VERBOSE.get() == 0
    {
        reovim_base::editor_globals::set_msg_scroll(0);
    }
    if reovim_base::editor_globals::msg_scroll() == 0 {
        reovim_msg_check_for_delay(false);
    }
    reovim_msg_start();
    if prev != 0 && reovim_base::editor_globals::msg_col() == 0 {
        reovim_msg_putchar(i32::from(b'\r'));
    }
    reovim_base::editor_globals::set_msg_scroll(scroll);
    reovim_base::editor_globals::set_msg_scrolled_ign(true);
    if text.to_bytes().is_empty() {
        crate::message::msg_progress_buf(&mut shown, c"bufwrite", c"running", 0, false, true);
    } else {
        let end = shown.iter().position(|&b| b == 0).unwrap_or(IOSIZE);
        let mut shown = shown[..end].to_vec();
        let start = crate::message::msg_may_trunc_bytes(false, &mut shown);
        crate::message::msg_outtrans_bytes(&shown[start..], 0, false);
    }
    reovim_msg_clr_eos();
    reovim_base::editor_globals::set_msg_scrolled_ign(false);
}
