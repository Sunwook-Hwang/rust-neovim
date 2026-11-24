//! Prompt and immediate-keystroke controllers compose Rust input and command-line kernels.
use super::{
    buffer::{self, BufferHost},
    os::{self, OsHost},
};
use crate::allocation::{self};
use core::{ffi::c_void, ptr};
mod retired;
#[repr(C)]
pub struct PromptHost {
    pub buffers: *const BufferHost,
    pub os: *const OsHost,
    pub no_wait: *mut i32,
    pub command_row: *mut i32,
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
        let prompt = allocation::reovim_xstrdup(
            input.io_buffer,
            (&raw const crate::foundations::memory_retired::reovim_allocation_host)
                .cast::<crate::allocation::AllocationHost>(),
        );
        let mut answer = 32;
        while !matches!(answer, 121 | 110) {
            answer = reovim_prompt_for_input(prompt, HLF_R, true, ptr::null_mut(), h);
            if matches!(answer, 3 | 27) {
                answer = 110;
                if !h.external_messages() {
                    h.put_character(answer);
                }
            }
        }
        *(&raw mut crate::startup::globals_retired::need_wait_return).cast::<bool>() =
            *(*(*(*h.buffers).input).messages).scrolled != 0;
        *h.no_wait -= 1;
        *mode = saved;
        h.set_mouse();
        allocation::reovim_xfree(
            prompt.cast(),
            (&raw const crate::foundations::memory_retired::reovim_allocation_host)
                .cast::<crate::allocation::AllocationHost>(),
        );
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
        let saved = *(&raw mut crate::startup::globals_retired::mapped_ctrl_c).cast::<i32>();
        *modifiers = 0;
        *(&raw mut crate::startup::globals_retired::mapped_ctrl_c).cast::<i32>() = 0;
        let mut bytes = ptr::null_mut::<u8>();
        let mut capacity = 150;
        let mut length = 0;
        let character = loop {
            h.flush();
            let mut maximum = (capacity - 6 - length) / 3;
            if bytes.is_null() {
                bytes = allocation::reovim_xmalloc(
                    capacity as usize,
                    (&raw const crate::foundations::memory_retired::reovim_allocation_host)
                        .cast::<crate::allocation::AllocationHost>(),
                )
                .cast();
            } else if maximum < 10 {
                capacity += 100;
                bytes = allocation::reovim_xrealloc(
                    bytes.cast(),
                    capacity as usize,
                    (&raw const crate::foundations::memory_retired::reovim_allocation_host)
                        .cast::<crate::allocation::AllocationHost>(),
                )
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
                    255 => K_ZERO,
                    _ => -(second as i32 + ((third as i32) << 8)),
                };
                if second == 252
                    || key == K_IGNORE
                    || (crate::cursor::mouse::reovim_is_mouse_key(key, b.mouse)
                        && key != K_LEFTMOUSE)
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
        allocation::reovim_xfree(
            bytes.cast(),
            (&raw const crate::foundations::memory_retired::reovim_allocation_host)
                .cast::<crate::allocation::AllocationHost>(),
        );
        *(&raw mut crate::startup::globals_retired::mapped_ctrl_c).cast::<i32>() = saved;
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
            allocation::reovim_xstrdup(
                *(*messages).kept,
                (&raw const crate::foundations::memory_retired::reovim_allocation_host)
                    .cast::<crate::allocation::AllocationHost>(),
            )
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
        *h.command_row = *(&raw const crate::startup::globals_retired::msg_row).cast::<i32>();
        h.flush();
        *b.no_mapping += 1;
        *b.allow_keys += 1;
        let response = crate::completion::reovim_getcmdline_prompt(
            -1,
            prompt,
            highlight,
            EXPAND_NOTHING,
            ptr::null(),
            core::mem::zeroed(),
            one_key,
            mouse_used,
            (&raw const crate::options::retired::REOVIM_OPTION_HOST)
                .cast::<crate::options::OptionHost>(),
        );
        *b.allow_keys -= 1;
        *b.no_mapping -= 1;
        if !response.is_null() {
            result = if one_key {
                *response.cast::<i8>() as i32
            } else {
                atoi(response)
            };
            allocation::reovim_xfree(
                response.cast(),
                (&raw const crate::foundations::memory_retired::reovim_allocation_host)
                    .cast::<crate::allocation::AllocationHost>(),
            );
        }
        if !saved.is_null() {
            h.keep(saved, *(*messages).kept_highlight);
            allocation::reovim_xfree(
                saved.cast(),
                (&raw const crate::foundations::memory_retired::reovim_allocation_host)
                    .cast::<crate::allocation::AllocationHost>(),
            );
        }
        result
    }
}
