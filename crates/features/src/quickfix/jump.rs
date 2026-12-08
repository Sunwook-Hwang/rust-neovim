//! Jump controllers preserve list invalidation, live window state and recovery order.
use super::{
    Entry, List, Stack, buffer, control, display, lifecycle, open, properties, retired,
    window_state,
};
use crate::{
    fold,
    garray::string_len,
    search::patterns,
    storage::{buffer::reovim_buffer_current_no_write, memline::Lines},
    value::{mbyte::Position, window},
};
use core::{ffi::c_void, ptr};
pub(super) const BUFFER_WINDOWS: usize = 136;
const FOLD_QUICKFIX: u32 = 32;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum JumpError {
    NoErrors,
    QfChanged,
    LocChanged,
    Winfixbuf,
    WinClosed,
}

impl JumpError {
    const fn changed(kind: i32) -> Self {
        if kind == 0 {
            Self::QfChanged
        } else {
            Self::LocChanged
        }
    }

    const fn message(self) -> &'static core::ffi::CStr {
        match self {
            Self::NoErrors => c"E42: No Errors",
            Self::QfChanged => c"E925: Current quickfix list was changed",
            Self::LocChanged => c"E926: Current location list was changed",
            Self::Winfixbuf => c"E1513: Cannot switch buffer. 'winfixbuf' is enabled",
            Self::WinClosed => c"E924: Current window was closed",
        }
    }
}

unsafe fn jump_error(err: JumpError) {
    // SAFETY: `err.message()` is a static NUL-terminated error string.
    unsafe {
        crate::message::emsg(err.message().as_ptr().cast());
    }
}
use crate::options::field;
unsafe fn help_window(s: *mut Stack, new: bool, opened: *mut bool) -> i32 {
    unsafe {
        let p = if *crate::value::window::host::tab_modifier() != 0 || new {
            ptr::null_mut()
        } else {
            open::reovim_qf_open_find_help()
        };
        if !p.is_null()
            && *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field(
                p,
                crate::value::window::WIN_BUFFER,
            ))
            .field(reovim_state::typed_refs::buf::WINDOWS)
                > 0
        {
            window::reovim_win_enter_ext(p, 1 | 8 | 16);
        } else {
            let mut flags = 0x20;
            if *crate::value::window::host::split_modifiers() == 0
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::WIDTH)
                    != *crate::value::window::host::columns()
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::WIDTH)
                    < 80
            {
                flags |= 8;
            }
            if (*s).kind == 1 && !new {
                flags |= 0x100;
            }
            if window::reovim_win_split(0, flags) == 0 {
                return 0;
            }
            *opened = true;
            if i64::from(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::HEIGHT),
            ) < *retired::p_hh_ptr()
            {
                window::reovim_win_setheight_win(
                    *retired::p_hh_ptr() as i32,
                    *crate::value::window::host::current_win(),
                );
            }
            if (*s).kind == 1 && !new {
                lifecycle::reovim_qf_set_location(*crate::value::window::host::current_win(), s);
            }
        }
        reovim_base::editor_globals::set_restart_edit(0);
        1
    }
}
unsafe fn usable_window(number: i32, new: bool, opened: *mut bool) -> i32 {
    unsafe {
        let reference: *mut Stack = if new {
            ptr::null_mut()
        } else {
            *field(
                *crate::value::window::host::current_win(),
                crate::quickfix::OFF_WIN_LL_REF,
            )
        };
        let mut selected = ptr::null_mut();
        let mut usable = false;
        if !reference.is_null() {
            selected = properties::reovim_qf_find_file_window(reference);
            usable = !selected.is_null();
        }
        if !usable {
            usable = !open::reovim_qf_open_find_normal().is_null();
        }
        if !usable && *retired::swb_flags_ptr() & crate::value::window::SWITCHBUF_USETAB != 0 {
            usable = open::reovim_qf_open_tab_file(number);
        }
        if (*crate::value::window::host::first_win() == *crate::value::window::host::last_win()
            && open::is_type(*crate::value::window::host::current_buf(), 2))
            || !usable
            || new
        {
            if open::reovim_qf_open_file(reference) != 1 {
                return 0;
            }
            *opened = true;
        } else if !(*field::<*mut Stack>(
            *crate::value::window::host::current_win(),
            crate::quickfix::OFF_WIN_LL_REF,
        ))
        .is_null()
        {
            open::reovim_qf_open_location_file(selected, number, reference);
        } else {
            open::reovim_qf_open_quick_file(number);
        }
        1
    }
}
unsafe fn goto_line(line: i32, column: i32, visual: i8, pattern: *mut u8) {
    unsafe {
        if pattern.is_null() {
            if line > 0 {
                let lines = field::<Lines>(
                    *crate::value::window::host::current_buf(),
                    crate::storage::memline::LINES_OFFSET,
                );
                (*field::<Position>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                ))
                .line = line.min((*lines).count);
            }
            if column > 0 {
                (*field::<Position>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                ))
                .extra = 0;
                if visual == 1 {
                    retired::coladvance(*crate::value::window::host::current_win(), column - 1);
                } else {
                    (*field::<Position>(
                        *crate::value::window::host::current_win(),
                        crate::value::window::host::win_cursor(),
                    ))
                    .col = column - 1;
                }
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::SET_CURSWANT) = 1;
                crate::upcalls_l5_cursor::reovim_upcall_l5c_check_cursor(
                    *crate::value::window::host::current_win(),
                );
            } else {
                crate::upcalls_l5_input::reovim_upcall_l5i_edit_beginline(1 | 4);
            }
        } else {
            let saved = *field::<Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            );
            (*field::<Position>(
                *crate::value::window::host::current_win(),
                crate::value::window::host::win_cursor(),
            ))
            .line = 0;
            if patterns::reovim_do_search(
                ptr::null_mut(),
                i32::from(b'/'),
                i32::from(b'/'),
                pattern,
                string_len(pattern),
                1,
                0x400,
                ptr::null_mut(),
            ) == 0
            {
                *field::<Position>(
                    *crate::value::window::host::current_win(),
                    crate::value::window::host::win_cursor(),
                ) = saved;
            }
        }
    }
}
unsafe fn edit_buffer(
    s: *mut Stack,
    e: *mut Entry,
    force: i32,
    previous: i32,
    opened: *mut bool,
) -> i32 {
    unsafe {
        let l = (*s).current_list_ptr();
        let tick = (*l).changed;
        let old = (*s).current;
        let kind = (*l).kind;
        let id = (*l).id;
        let mut result = 1;
        if (*e).kind == 1 {
            if !crate::upcalls_l4_eval::reovim_upcall_l4e_cmd_can_abandon(
                *crate::value::window::host::current_buf(),
                force != 0,
            ) {
                reovim_buffer_current_no_write();
                return 0;
            }
            result = crate::upcalls_l4_eval::reovim_upcall_l4e_do_ecmd(
                (*e).buffer,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                1,
                1 + 2,
                if previous
                    == *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .field(reovim_state::typed_refs::win::HANDLE)
                {
                    *crate::value::window::host::current_win()
                } else {
                    ptr::null_mut()
                },
            );
        } else {
            let number = (*e).buffer;
            if force == 0
                && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::FIXBUF)
                    != 0
                && *reovim_state::typed_refs::BufferRef::from_raw_unchecked(
                    *crate::value::window::host::current_buf(),
                )
                .field(reovim_state::typed_refs::buf::NUMBER)
                    != number
            {
                if (*s).kind == 1 {
                    jump_error(JumpError::Winfixbuf);
                    return 0;
                }
                let p = *crate::value::window::host::prev_win();
                if window::reovim_tabpage_win_valid(*crate::value::window::host::current_tab(), p)
                    && *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                        .field(reovim_state::typed_refs::win::FIXBUF)
                        == 0
                    && !open::is_type(
                        *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                            .field(reovim_state::typed_refs::win::BUFFER)
                            .cast(),
                        2,
                    )
                {
                    window::reovim_win_goto(p);
                }
                if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::FIXBUF)
                    != 0
                {
                    if window::reovim_win_split(0, 0) == 1 {
                        *opened = true;
                    }
                    if *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .field(reovim_state::typed_refs::win::FIXBUF)
                        != 0
                    {
                        jump_error(JumpError::Winfixbuf);
                        result = 0;
                    }
                }
            }
            if result == 1 {
                result = window::reovim_buflist_getfile(number, 1, 1 | 4, force);
            }
        }
        if kind == 1 {
            let p = window::reovim_win_id2wp(previous);
            if p.is_null()
                && *field::<*mut Stack>(
                    *crate::value::window::host::current_win(),
                    crate::quickfix::OFF_WIN_LL,
                ) != s
            {
                jump_error(JumpError::WinClosed);
                *opened = false;
                return 6;
            }
        }
        if kind == 0 && !window_state::reovim_qf_valid_id(ptr::null_mut(), id) {
            jump_error(JumpError::changed(0));
            return 6;
        }
        if old != (*s).current || tick != (*l).changed || !control::reovim_qf_entry_present(l, e) {
            jump_error(JumpError::changed(kind));
            return 6;
        }
        result
    }
}
#[allow(clippy::too_many_arguments)]
unsafe fn to_buffer(
    s: *mut Stack,
    index: i32,
    e: *mut Entry,
    force: i32,
    previous: i32,
    opened: *mut bool,
    openfold: i32,
    print: bool,
) -> i32 {
    unsafe {
        let old = *crate::value::window::host::current_buf();
        let line = (*field::<Position>(
            *crate::value::window::host::current_win(),
            crate::value::window::host::win_cursor(),
        ))
        .line;
        let mut result = 1;
        if (*e).buffer != 0 {
            result = edit_buffer(s, e, force, previous, opened);
            if result != 1 {
                return result;
            }
        }
        if *crate::value::window::host::current_buf() == old {
            crate::upcalls_l5_edit::reovim_upcall_l5e_m_setpcmark();
        }
        goto_line((*e).line, (*e).column, (*e).visual, (*e).pattern);
        if *retired::fdo_flags_ptr() & FOLD_QUICKFIX != 0 && openfold != 0 {
            fold::reovim_fold_open_cursor();
        }
        if print {
            display::reovim_qf_display_jump(s, index, e, old, line);
        }
        result
    }
}
unsafe fn open_window(s: *mut Stack, e: *mut Entry, new: bool, opened: *mut bool) -> i32 {
    unsafe {
        let l = (*s).current_list_ptr();
        let tick = (*l).changed;
        let old = (*s).current;
        let kind = (*l).kind;
        if (*e).kind == 1
            && (!open::is_type(
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                    *crate::value::window::host::current_win(),
                )
                .field(reovim_state::typed_refs::win::BUFFER)
                .cast(),
                0,
            ) || *crate::value::window::host::tab_modifier() != 0)
            && help_window(s, new, opened) == 0
        {
            return 0;
        }
        if old != (*s).current || tick != (*l).changed || !control::reovim_qf_entry_present(l, e) {
            jump_error(JumpError::changed(kind));
            return 6;
        }
        if open::is_type(*crate::value::window::host::current_buf(), 2) && !*opened {
            if (*e).buffer == 0 {
                return 2;
            }
            if usable_window((*e).buffer, new, opened) == 0 {
                return 0;
            }
        }
        if old != (*s).current || tick != (*l).changed || !control::reovim_qf_entry_present(l, e) {
            jump_error(JumpError::changed(kind));
            return 6;
        }
        1
    }
}

/// # Safety
/// Live Quickfix and editor state satisfy the corresponding Native jump contract.
pub unsafe extern "C-unwind" fn reovim_qf_jump_new(
    mut s: *mut Stack,
    direction: i32,
    number: i32,
    force: i32,
    new: bool,
) {
    // SAFETY: Caller supplies optional valid `Stack*` on the editor main thread.
    unsafe {
        let old_switch = *retired::p_swb_ptr();
        let old_flags = *retired::swb_flags_ptr();
        let key = *retired::key_typed_ptr();
        if s.is_null() {
            s = *super::global();
            assert!(!s.is_null());
        }
        if s.as_ref().is_none_or(super::Stack::is_empty)
            || (*s).current_list().is_none_or(super::List::is_empty)
        {
            jump_error(JumpError::NoErrors);
            return;
        }
        super::reovim_qf_increment_busy();
        let l = (*s).current_list_ptr();
        let old_e = (*l).current;
        let old_index = (*l).index;
        let mut index = old_index;
        let mut e = control::reovim_qf_get_entry(l, number, direction, &mut index);
        if e.is_null() {
            e = old_e;
            index = old_index;
        } else {
            (*l).index = index;
            (*l).current = e;
            let print = !buffer::reovim_qf_buffer_position(s, old_index);
            let previous = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                *crate::value::window::host::current_win(),
            )
            .field(reovim_state::typed_refs::win::HANDLE);
            let mut opened = false;
            let result = open_window(s, e, new, &mut opened);
            if result == 0 {
                e = old_e;
                index = old_index;
            } else if result == 6 {
                s = ptr::null_mut();
                e = ptr::null_mut();
            } else if result != 2 {
                let result = to_buffer(
                    s,
                    index,
                    e,
                    force,
                    previous,
                    &mut opened,
                    i32::from(key),
                    print,
                );
                if result == 6 {
                    s = ptr::null_mut();
                    e = ptr::null_mut();
                }
                if result != 1 {
                    if opened {
                        window::reovim_win_close(
                            *crate::value::window::host::current_win(),
                            true,
                            false,
                        );
                    }
                    if !e.is_null() && (*e).buffer != 0 {
                        e = old_e;
                        index = old_index;
                    }
                }
            }
        }
        if !s.is_null() {
            (*l).current = e;
            (*l).index = index;
        }
        if *retired::p_swb_ptr() != old_switch
            && *retired::p_swb_ptr() == crate::value::window::host::empty_option()
        {
            *retired::p_swb_ptr() = old_switch;
            *retired::swb_flags_ptr() = old_flags;
        }
        super::reovim_qf_decrement_busy();
    }
}
/// # Safety
/// Live Quickfix and editor state satisfy the corresponding Native jump contract.
pub unsafe extern "C-unwind" fn reovim_qf_jump(
    s: *mut Stack,
    direction: i32,
    number: i32,
    force: i32,
) {
    // SAFETY: Caller supplies optional valid `Stack*` on the editor main thread.
    unsafe { reovim_qf_jump_new(s, direction, number, force, false) }
}

/// # Safety
/// Live Quickfix and editor state satisfy the corresponding Native jump contract.
pub unsafe extern "C-unwind" fn reovim_qf_jump_first(s: *mut Stack, id: u32, force: i32) {
    // SAFETY: `s` is a valid `Stack*` on the editor main thread.
    unsafe {
        if !(*s).restore(id) || !window::reovim_check_can_set_curbuf_forceit(force) {
            return;
        }
        if !(*s).current_list().is_none_or(super::List::is_empty) {
            reovim_qf_jump_new(s, 0, 0, force, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::JumpError;

    #[test]
    fn jump_error_changed_maps_quickfix_and_location_kinds() {
        assert_eq!(JumpError::changed(0), JumpError::QfChanged);
        assert_eq!(JumpError::changed(1), JumpError::LocChanged);
        assert_eq!(JumpError::NoErrors.message(), c"E42: No Errors");
        assert_eq!(
            JumpError::Winfixbuf.message(),
            c"E1513: Cannot switch buffer. 'winfixbuf' is enabled"
        );
    }
}
