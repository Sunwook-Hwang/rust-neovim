//! Prompt and immediate-keystroke controllers compose Rust input and command-line kernels.
use super::{
    buffer::{self, BufferHost},
    os::{self, OsHost},
};
use crate::{
    allocation::{self, AllocationHost},
    options::OptionHost,
};
use core::{ffi::c_void, ptr};
mod retired;
#[repr(C)]
pub struct PromptHost {
    pub buffers: *const BufferHost,
    pub os: *const OsHost,
    pub options: *const OptionHost,
    pub allocation: *const AllocationHost,
    pub byte_lengths: *const u8,
    pub mapped_control_c: *mut i32,
    pub no_wait: *mut i32,
    pub wait_return: *mut bool,
    pub scrolled: *const i32,
    pub keep_message: *const *mut u8,
    pub keep_highlight: *const i32,
    pub command_row: *mut i32,
    pub message_row: *const i32,
    pub return_highlight: i32,
    pub expand_nothing: i32,
    pub ignore_key: i32,
    pub left_mouse: i32,
    pub zero_key: i32,
    pub translate: unsafe extern "C" fn(*const u8) -> *const u8,
}
impl PromptHost {
    #[inline]
    pub(crate) unsafe fn set_mouse(&self) {
        unsafe {
            let m = (*(*self.buffers).input).messages;
            crate::ui::reovim_ui_cursor_shape((*m).ui);
            crate::ui::reovim_ui_check_mouse((*m).ui)
        }
    }

    #[inline]
    pub(crate) unsafe fn flush(&self) {
        unsafe {
            let m = (*(*self.buffers).input).messages;
            crate::ui::reovim_ui_flush((*m).ui)
        }
    }
    #[inline]
    pub(crate) unsafe fn external_messages(&self) -> bool {
        unsafe {
            let m = (*(*self.buffers).input).messages;
            crate::ui::reovim_ui_has(4, (*m).ui)
        }
    }
    #[inline]
    pub(crate) unsafe fn put_character(&self, character: i32) {
        unsafe {
            let m = (*(*self.buffers).input).messages;
            crate::message::reovim_msg_putchar(character, m)
        }
    }
    #[inline]
    pub(crate) unsafe fn keep(&self, text: *const u8, highlight: i32) {
        unsafe {
            let m = (*(*self.buffers).input).messages;
            crate::message::reovim_set_keep_msg(text, highlight, m)
        }
    }
}

unsafe extern "C" {
    fn snprintf(out: *mut u8, size: usize, format: *const u8, ...) -> i32;
    fn atoi(text: *const u8) -> i32;
}
/// # Safety
/// Native global state and prompt services are live; prompt callbacks may reenter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_ask_yesno(question: *const u8, host: *const PromptHost) -> i32 {
    unsafe {
        let h = &*host;
        let b = &*h.buffers;
        let input = &*b.input;
        let mode = (*b.state).mode.cast_mut();
        let saved = *mode;
        *h.no_wait += 1;
        let format = (h.translate)(c"%s (y/n)?".as_ptr().cast());
        snprintf(input.io_buffer, input.io_capacity, format, question);
        let prompt = allocation::reovim_xstrdup(input.io_buffer, h.allocation);
        let mut answer = 32;
        while !matches!(answer, 121 | 110) {
            answer = reovim_prompt_for_input(prompt, h.return_highlight, true, ptr::null_mut(), h);
            if matches!(answer, 3 | 27) {
                answer = 110;
                if !h.external_messages() {
                    h.put_character(answer);
                }
            }
        }
        *h.wait_return = *(*(*(*h.buffers).input).messages).scrolled != 0;
        *h.no_wait -= 1;
        *mode = saved;
        h.set_mouse();
        allocation::reovim_xfree(prompt.cast(), h.allocation);
        answer
    }
}
/// # Safety
/// Buffer and event services obey Native input_get/fix-input contracts, including its length update order.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_keystroke(events: *mut c_void, host: *const PromptHost) -> i32 {
    unsafe {
        let h = &*host;
        let b = &*h.buffers;
        let modifiers = b.modifiers.cast_mut();
        let saved = *h.mapped_control_c;
        *modifiers = 0;
        *h.mapped_control_c = 0;
        let mut bytes = ptr::null_mut::<u8>();
        let mut capacity = 150;
        let mut length = 0;
        let character = loop {
            h.flush();
            let mut maximum = (capacity - 6 - length) / 3;
            if bytes.is_null() {
                bytes = allocation::reovim_xmalloc(capacity as usize, h.allocation).cast();
            } else if maximum < 10 {
                capacity += 100;
                bytes = allocation::reovim_xrealloc(bytes.cast(), capacity as usize, h.allocation)
                    .cast();
                maximum = (capacity - 6 - length) / 3;
            }
            let mut count = os::reovim_input_get(
                bytes.add(length as usize),
                maximum,
                if length == 0 { -1 } else { 100 },
                0,
                events,
                h.os,
            );
            if count > 0 {
                count = buffer::reovim_fix_input_buffer(bytes.add(length as usize), count, b);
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
                    255 => h.zero_key,
                    _ => -(second as i32 + ((third as i32) << 8)),
                };
                if second == 252
                    || key == h.ignore_key
                    || (crate::cursor::mouse::reovim_is_mouse_key(key, b.mouse)
                        && key != h.left_mouse)
                {
                    if second == 252 {
                        *modifiers = third as i32;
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
        allocation::reovim_xfree(bytes.cast(), h.allocation);
        *h.mapped_control_c = saved;
        buffer::reovim_merge_modifiers(character, modifiers, b)
    }
}
/// # Safety
/// Command-line and keep-message storage have Native ownership; callbacks retain Native ordering.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_prompt_for_input(
    mut prompt: *mut u8,
    highlight: i32,
    one_key: bool,
    mouse_used: *mut bool,
    host: *const PromptHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let b = &*h.buffers;
        let mut result = if one_key { 27 } else { 0 };
        let messages = (*b.input).messages;
        let saved = if (*(*messages).kept).is_null() {
            ptr::null_mut()
        } else {
            allocation::reovim_xstrdup(*(*messages).kept, h.allocation)
        };
        if prompt.is_null() {
            prompt = (h.translate)(if mouse_used.is_null() {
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
        *h.command_row = *h.message_row;
        h.flush();
        *b.no_mapping += 1;
        *b.allow_keys += 1;
        let response = crate::completion::reovim_getcmdline_prompt(
            -1,
            prompt,
            highlight,
            h.expand_nothing,
            ptr::null(),
            core::mem::zeroed(),
            one_key,
            mouse_used,
            h.options,
        );
        *b.allow_keys -= 1;
        *b.no_mapping -= 1;
        if !response.is_null() {
            result = if one_key {
                *response.cast::<i8>() as i32
            } else {
                atoi(response)
            };
            allocation::reovim_xfree(response.cast(), h.allocation);
        }
        if !saved.is_null() {
            h.keep(saved, *(*messages).kept_highlight);
            allocation::reovim_xfree(saved.cast(), h.allocation);
        }
        result
    }
}
