//! Menu completion preserves the two independent Native iteration cursors.
use super::ownership::{Menu, reovim_menu_name_skip};
use super::retired;
use crate::allocation::reovim_xmemdupz;
use core::ptr;
#[repr(C)]
pub struct CompletionCursor {
    pub menu: *mut Menu,
    pub advance: bool,
    pub buffer: [u8; 257],
}
fn white(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}

/// Pure Safe Rust formatter for submenu completion labels: copies up to `out.len() - 2` bytes
/// and appends the `\x01\0` submenu marker.
fn format_submenu_label(out: &mut [u8], text: &[u8]) -> usize {
    let max_copy = out.len().saturating_sub(2);
    let end = text.len().min(max_copy);
    out[..end].copy_from_slice(&text[..end]);
    if out.len() >= end + 2 {
        out[end] = 1;
        out[end + 1] = 0;
    }
    end
}
/// # Safety
/// Arguments, context/pattern fields and completion state follow Native contracts.
pub(crate) unsafe fn reovim_set_context_in_menu_cmd(
    context: *mut i32,
    pattern: *mut *mut u8,
    command: *const u8,
    mut argument: *mut u8,
    force: bool,
) -> *mut u8 {
    unsafe {
        *context = -2;
        let mut p = argument;
        while *p != 0 && ((*p).is_ascii_digit() || *p == b'.') {
            p = p.add(1);
        }
        if !white(*p) {
            if super::prefix(argument, b"enable")
                && (*argument.add(6) == 0 || white(*argument.add(6)))
            {
                p = argument.add(6);
            } else if super::prefix(argument, b"disable")
                && (*argument.add(7) == 0 || white(*argument.add(7)))
            {
                p = argument.add(7);
            } else {
                p = argument;
            }
        }
        while *p != 0 && white(*p) {
            p = p.add(1);
        }
        argument = p;
        let mut after_dot = p;
        while *p != 0 && !white(*p) {
            if matches!(*p, b'\\' | 22) && *p.add(1) != 0 {
                p = p.add(1);
            } else if *p == b'.' {
                after_dot = p.add(1);
            }
            p = p.add(1);
        }
        let names = !((*command == b't' && *command.add(1) == b'e') || *command == b'p');
        *retired::expand_emenu.get() = i32::from(*command == b'e');
        if names && white(*p) {
            return ptr::null_mut();
        }
        if *p == 0 {
            let mut unmenu = false;
            *retired::expand_modes.get() =
                super::reovim_get_menu_cmd_modes(command, force, ptr::null_mut(), &mut unmenu);
            if !unmenu {
                *retired::expand_modes.get() = 127;
            }
            let mut menu = *crate::startup::globals_retired::root_menu
                .get()
                .cast_const()
                .cast::<*mut Menu>();
            let path = if after_dot != argument {
                reovim_xmemdupz(
                    argument.cast(),
                    after_dot.offset_from(argument) as usize - 1,
                )
                .cast::<u8>()
            } else {
                ptr::null_mut()
            };
            let mut name = path;
            while !name.is_null() && *name != 0 {
                p = reovim_menu_name_skip(name);
                while !menu.is_null() {
                    if super::reovim_menu_name_equal(
                        name,
                        (*menu).name,
                        (*menu).displayed,
                        (*menu).english,
                        (*menu).english_displayed,
                    ) {
                        if (*p != 0 && (*menu).children.is_null())
                            || (*menu).modes & *retired::expand_modes.get() == 0
                        {
                            reovim_base::allocation::ops::free(path.cast());
                            return ptr::null_mut();
                        }
                        break;
                    }
                    menu = (*menu).next;
                }
                if menu.is_null() {
                    reovim_base::allocation::ops::free(path.cast());
                    return ptr::null_mut();
                }
                name = p;
                menu = (*menu).children;
            }
            reovim_base::allocation::ops::free(path.cast());
            *context = if names {
                retired::EXPAND_MENUNAMES
            } else {
                retired::EXPAND_MENUS
            };
            *pattern = after_dot;
            *retired::expand_menu.get() = menu;
        } else {
            *context = 0;
        }
        ptr::null_mut()
    }
}
/// # Safety
/// Cursor is the corresponding independent Native static; returned pointers are
/// borrowed. The extra byte holds the terminator after a truncated name and
/// its magic separator; the original 256-byte copy limit remains unchanged.
pub(crate) unsafe fn reovim_get_menu_completion(
    index: i32,
    names_only: bool,
    cursor: *mut CompletionCursor,
) -> *mut u8 {
    unsafe {
        if index == 0 {
            (*cursor).menu = *retired::expand_menu.get();
            (*cursor).advance = false;
        }
        let mut menu = (*cursor).menu;
        while !menu.is_null() {
            let displayed = (*menu).displayed;
            let skip = if names_only {
                super::reovim_menu_is_hidden(displayed)
                    || super::reovim_menu_is_separator(displayed)
                    || (*menu).children.is_null()
            } else {
                super::reovim_menu_is_hidden(displayed)
                    || (*retired::expand_emenu.get() != 0
                        && super::reovim_menu_is_separator(displayed))
                    || *displayed.add(crate::options::bytes(displayed).len() - 1) == b'.'
            };
            if !skip {
                break;
            }
            menu = (*menu).next;
        }
        (*cursor).menu = menu;
        if menu.is_null() {
            return ptr::null_mut();
        }
        let mut text = c"".as_ptr().cast_mut().cast::<u8>();
        if (*menu).modes & *retired::expand_modes.get() != 0 {
            text = if (*cursor).advance {
                (*menu).english_displayed
            } else {
                if (*menu).english_displayed.is_null() {
                    (*cursor).advance = true;
                }
                (*menu).displayed
            };
            if !names_only && !(*menu).children.is_null() {
                let src = core::ffi::CStr::from_ptr(text.cast()).to_bytes();
                format_submenu_label(&mut (*cursor).buffer, src);
                text = (*cursor).buffer.as_mut_ptr();
            }
        }
        if (*cursor).advance {
            (*cursor).menu = (*menu).next;
        }
        (*cursor).advance = !(*cursor).advance;
        text
    }
}

#[cfg(test)]
mod completion_safe_tests {
    use super::format_submenu_label;

    #[test]
    fn format_submenu_label_appends_marker_and_truncates_safely() {
        let mut buf = [0xAAu8; 257];
        let n = format_submenu_label(&mut buf, b"File");
        assert_eq!(n, 4);
        assert_eq!(&buf[..6], b"File\x01\0");

        let long = [b'x'; 300];
        let n2 = format_submenu_label(&mut buf, &long);
        assert_eq!(n2, 255);
        assert_eq!(&buf[..255], &long[..255]);
        assert_eq!(buf[255], 1);
        assert_eq!(buf[256], 0);
    }
}
