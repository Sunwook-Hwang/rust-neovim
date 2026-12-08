//! Quickfix window creation and file-window selection preserve live editor state.
use super::{Stack, buffer, command, lifecycle, properties, retired, window_state};
use crate::{
    options::{self, OptionData, OptionString, OptionValue},
    storage::buffer::reovim_buffer_type,
    upcalls_l4_eval::reovim_upcall_l4e_do_ecmd as reovim_do_ecmd,
    value::abi_types::Exarg,
    value::{mbyte::Position, window},
};
use core::{ffi::c_void, ptr};
const OPTION_IDS: [i32; 4] = [297, 29, 27, 109];
const USE_LAST: u32 = 32;
use crate::options::field;

/// Pure Safe Rust split-flag builder for opening a new quickfix/location window.
#[inline]
pub(crate) const fn qf_split_flags(has_split_modifiers: bool, is_quickfix: bool) -> i32 {
    let mut flags = if has_split_modifiers {
        0
    } else if is_quickfix {
        0x10
    } else {
        0x40
    };
    flags |= 0x100;
    if is_quickfix {
        flags |= 0x400;
    }
    flags
}

/// Pure Safe Rust `do_ecmd` flag builder for quickfix buffer attachment.
#[inline]
pub(crate) const fn qf_ecmd_flags(has_existing_buf: bool) -> i32 {
    0x01 + 0x40 + if has_existing_buf { 0x04 } else { 0 }
}

/// Pure Safe Rust check for whether a horizontal quickfix window should be resized.
#[inline]
pub(crate) const fn qf_should_resize_height(
    target: i32,
    height: i32,
    hsep: i32,
    status_height: i32,
    tabline_height: i32,
    cmdline_row: i32,
) -> bool {
    target != height && height + hsep + status_height + tabline_height < cmdline_row
}

pub(super) unsafe fn is_type(b: *mut c_void, t: i32) -> bool {
    // SAFETY: Caller passes a live `buf_T*` on the editor main thread.
    unsafe { reovim_buffer_type(b, t) }
}
unsafe fn reset() {
    // SAFETY: `curwin` is live on the editor main thread.
    unsafe {
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::SCROLLBIND) = 0;
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::CURSORBIND) = 0;
    }
}
/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub unsafe extern "C-unwind" fn reovim_qf_open_find_help() -> *mut c_void {
    // SAFETY: `firstwin` list is live on the editor main thread.
    unsafe {
        let mut p = *crate::value::window::host::first_win();
        while !p.is_null() {
            if is_type(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                0,
            ) && !*reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .field(reovim_state::typed_refs::win::HIDE)
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::FOCUSABLE)
            {
                return p;
            }
            p = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .field(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub unsafe extern "C-unwind" fn reovim_qf_open_find_normal() -> *mut c_void {
    // SAFETY: `firstwin` list is live on the editor main thread.
    unsafe {
        let mut p = *crate::value::window::host::first_win();
        while !p.is_null() {
            if is_type(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                1,
            ) {
                return p;
            }
            p = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .field(reovim_state::typed_refs::win::NEXT)
                .cast();
        }
        ptr::null_mut()
    }
}
unsafe fn goto_quickfix(s: *mut Stack, resize: bool, size: i32, vertical: bool) -> i32 {
    // SAFETY: `s` and editor windows are live on the editor main thread.
    unsafe {
        let p = properties::reovim_qf_find_window(s);
        if p.is_null() {
            return 0;
        }
        window::reovim_win_goto(p);
        if resize {
            if vertical {
                if size
                    != *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                        .field(reovim_state::typed_refs::win::WIDTH)
                {
                    window::reovim_win_setwidth_win(
                        size,
                        *crate::value::window::host::current_win(),
                    );
                }
            } else if qf_should_resize_height(
                size,
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::HEIGHT),
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::HSEP),
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::STATUS_HEIGHT),
                window::reovim_tabline_height(),
                *crate::value::window::host::cmdline_row(),
            ) {
                window::reovim_win_setheight_win(size, *crate::value::window::host::current_win());
            }
        }
        1
    }
}
/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub unsafe extern "C-unwind" fn reovim_qf_open_tab_file(number: i32) -> bool {
    // SAFETY: Tabpage and window lists are live on the editor main thread.
    unsafe {
        let mut t = *crate::value::window::host::first_tab();
        while !t.is_null() {
            let mut p = if t == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
                    .field(reovim_state::typed_refs::tab::FIRST)
                    .cast()
            };
            while !p.is_null() {
                if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field(
                    p,
                    crate::value::window::WIN_BUFFER,
                ))
                .field(reovim_state::typed_refs::buf::NUMBER)
                    == number
                {
                    window::reovim_goto_tabpage_win(t, p);
                    return true;
                }
                p = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            t = *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(t)
                .field(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        false
    }
}
/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub unsafe extern "C-unwind" fn reovim_qf_open_location_file(
    mut p: *mut c_void,
    number: i32,
    reference: *mut Stack,
) {
    // SAFETY: Window and stack pointers obey Neovim main-thread contracts.
    unsafe {
        if p.is_null() {
            let mut candidate = *crate::value::window::host::first_win();
            while !candidate.is_null() {
                if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field(
                    candidate,
                    crate::value::window::WIN_BUFFER,
                ))
                .field(reovim_state::typed_refs::buf::NUMBER)
                    == number
                {
                    p = candidate;
                    break;
                }
                candidate = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(candidate)
                    .field(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            if p.is_null() {
                p = *crate::value::window::host::current_win();
                loop {
                    if is_type(
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                            .field(reovim_state::typed_refs::win::BUFFER)
                            .cast(),
                        1,
                    ) {
                        break;
                    }
                    let previous = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                        .field(reovim_state::typed_refs::win::PREV);
                    p = if previous.is_null() {
                        *crate::value::window::host::last_win()
                    } else {
                        previous
                    };
                    if p == *crate::value::window::host::current_win() {
                        break;
                    }
                }
            }
        }
        window::reovim_win_goto(p);
        if (*field::<*mut Stack>(p, crate::quickfix::OFF_WIN_LL)).is_null() && !reference.is_null()
        {
            lifecycle::reovim_qf_set_location(p, reference);
        }
    }
}
/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub unsafe extern "C-unwind" fn reovim_qf_open_quick_file(number: i32) {
    // SAFETY: Window lists and switchbuf flags are live on the editor main thread.
    unsafe {
        let mut p = *crate::value::window::host::current_win();
        let mut alternate: *mut c_void = ptr::null_mut();
        loop {
            if *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field(
                p,
                crate::value::window::WIN_BUFFER,
            ))
            .field(reovim_state::typed_refs::buf::NUMBER)
                == number
            {
                break;
            }
            let previous = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .field(reovim_state::typed_refs::win::PREV);
            p = if previous.is_null() {
                *crate::value::window::host::last_win()
            } else {
                previous
            };
            if is_type(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                2,
            ) && (*field::<*mut Stack>(p, crate::quickfix::OFF_WIN_LL_REF)).is_null()
            {
                let previous = *crate::value::window::host::prev_win();
                if *retired::swb_flags_ptr() & USE_LAST != 0
                    && window::reovim_tabpage_win_valid(
                        *crate::value::window::host::current_tab(),
                        previous,
                    )
                    && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(previous)
                        .field(reovim_state::typed_refs::win::FIXBUF)
                        == 0
                {
                    p = previous;
                } else if !alternate.is_null() {
                    p = alternate;
                } else {
                    let previous = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .field(reovim_state::typed_refs::win::PREV);
                    p = if !previous.is_null() {
                        previous
                    } else {
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                            *crate::value::window::host::current_win(),
                        )
                        .field(reovim_state::typed_refs::win::NEXT)
                        .cast()
                    };
                }
                break;
            }
            if alternate.is_null()
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::PREVIEW)
                    == 0
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                    .field(reovim_state::typed_refs::win::FIXBUF)
                    == 0
                && is_type(
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        .cast(),
                    1,
                )
            {
                alternate = p;
            }
        }
        window::reovim_win_goto(p);
    }
}
/// # Safety
/// Native windows, buffers, options and Quickfix lists obey their live-state contracts.
pub unsafe extern "C-unwind" fn reovim_qf_open_file(reference: *mut Stack) -> i32 {
    // SAFETY: `reference` is null or a live `Stack*` on the editor main thread.
    unsafe {
        let flags = 0x80 | if reference.is_null() { 0 } else { 0x100 };
        if window::reovim_win_split(0, flags) == 0 {
            return 0;
        }
        *retired::p_swb_ptr() = crate::value::window::host::empty_option();
        *retired::swb_flags_ptr() = 0;
        reset();
        if !reference.is_null() {
            lifecycle::reovim_qf_set_location(
                *crate::value::window::host::current_win(),
                reference,
            );
        }
        1
    }
}
unsafe fn option(slot: usize, text: Option<&'static [u8]>) {
    unsafe {
        let value = if let Some(s) = text {
            OptionValue {
                kind: 2,
                data: OptionData {
                    string: OptionString {
                        data: s.as_ptr().cast_mut(),
                        size: s.len() - 1,
                    },
                },
            }
        } else {
            OptionValue {
                kind: 0,
                data: OptionData { boolean: 0 },
            }
        };
        options::reovim_set_option_value_give_err(OPTION_IDS[slot], value, retired::OPT_LOCAL);
    }
}
unsafe fn set_options() {
    unsafe {
        option(0, None);
        option(1, Some(b"quickfix\0"));
        option(2, Some(b"hide\0"));
        reset();
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::DIFF) = 0;
        option(3, Some(b"manual\0"));
    }
}
unsafe fn open_new(s: *mut Stack, height: i32) -> i32 {
    unsafe {
        let mut old = *crate::value::window::host::current_win();
        let tab = *crate::value::window::host::current_tab();
        let b = window_state::reovim_qf_find_buffer(s);
        let previous = *crate::value::window::host::current_win();
        let flags = qf_split_flags(
            *crate::value::window::host::split_modifiers() != 0,
            (*s).kind == 0,
        );
        if window::reovim_win_split(height, flags) == 0 {
            return 0;
        }
        reset();
        if (*s).kind == 1 {
            *field::<*mut Stack>(
                *crate::value::window::host::current_win(),
                crate::quickfix::OFF_WIN_LL_REF,
            ) = s;
            (*s).refs += 1;
        }
        if old != *crate::value::window::host::current_win() {
            old = ptr::null_mut();
        }
        let number = if b.is_null() {
            0
        } else {
            *reovim_state::typed_refs::BufferRef::from_raw_unchecked(b)
                .field(reovim_state::typed_refs::buf::NUMBER)
        };
        let flags = qf_ecmd_flags(!b.is_null());
        if reovim_do_ecmd(
            number,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            1,
            flags,
            old,
        ) == 0
        {
            return 0;
        }
        if b.is_null() {
            (*s).buffer = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                *crate::value::window::host::current_buf(),
            )
            .field(reovim_state::typed_refs::buf::NUMBER);
        }
        if !is_type(*crate::value::window::host::current_buf(), 2) {
            set_options();
        }
        if *crate::value::window::host::current_tab() == tab
            && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::WIDTH)
                == *crate::value::window::host::columns()
        {
            window::reovim_win_setheight_win(height, *crate::value::window::host::current_win());
        }
        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
            *crate::value::window::host::current_win(),
        )
        .field(reovim_state::typed_refs::win::FIXHEIGHT) = 1;
        if window::reovim_tabpage_win_valid(*crate::value::window::host::current_tab(), previous) {
            *crate::value::window::host::prev_win() = previous;
        }
        1
    }
}
/// # Safety
/// Native supplies a live Ex command and the canonical Quickfix owner.
pub unsafe extern "C-unwind" fn reovim_qf_open(e: *mut Exarg) {
    // SAFETY: `e` is a live `exarg_T*` on the editor main thread.
    unsafe {
        let s = command::reovim_qf_command_stack(e, true);
        if s.is_null() {
            return;
        }
        super::reovim_qf_increment_busy();
        let height = if (*e).addr_count != 0 { (*e).line2 } else { 10 };
        crate::value::window::eval_retired::reset_VIsual_and_resel();
        let mut status = 0;
        if *crate::value::window::host::tab_modifier() == 0 {
            status = goto_quickfix(
                s,
                (*e).addr_count != 0,
                height,
                *crate::value::window::host::split_modifiers() & 2 != 0,
            );
        }
        if status == 0 && open_new(s, height) == 0 {
            super::reovim_qf_decrement_busy();
            return;
        }
        let l = (*s).lists.add((*s).current as usize);
        buffer::reovim_qf_buffer_title(l);
        let line = (*l).index;
        buffer::reovim_qf_buffer_fill(
            l,
            *crate::value::window::host::current_buf(),
            ptr::null_mut(),
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::HANDLE),
        );
        super::reovim_qf_decrement_busy();
        let p = field::<Position>(
            *crate::value::window::host::current_win(),
            crate::value::window::host::win_cursor(),
        );
        (*p).line = line;
        (*p).col = 0;
        crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(
            *crate::value::window::host::current_win(),
        );
        crate::upcalls_l5_cursor::reovim_upcall_l5c_update_topline(
            *crate::value::window::host::current_win(),
        );
    }
}
/// # Safety
/// Native supplies a live Ex command and the canonical Quickfix owner.
pub use reovim_qf_open as reovim_qf_open_native;

#[cfg(test)]
mod tests {
    use super::{qf_ecmd_flags, qf_should_resize_height, qf_split_flags};

    #[test]
    fn qf_open_flag_and_resize_helpers_match_vim_rules() {
        assert_eq!(qf_split_flags(false, true), 0x10 | 0x100 | 0x400);
        assert_eq!(qf_split_flags(false, false), 0x40 | 0x100);
        assert_eq!(qf_split_flags(true, true), 0x100 | 0x400);
        assert_eq!(qf_split_flags(true, false), 0x100);
        assert_eq!(qf_ecmd_flags(false), 0x41);
        assert_eq!(qf_ecmd_flags(true), 0x45);
        assert!(qf_should_resize_height(10, 5, 1, 1, 1, 20));
        assert!(!qf_should_resize_height(5, 5, 1, 1, 1, 20));
        assert!(!qf_should_resize_height(10, 17, 1, 1, 1, 20));
    }
}
