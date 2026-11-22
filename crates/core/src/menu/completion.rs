//! Menu completion preserves the two independent Native iteration cursors.
use super::ownership::{Menu, StringHost, reovim_menu_name_skip};
use crate::allocation::reovim_xmemdupz;
use core::ptr;
#[repr(C)]
pub struct CompletionHost {
    pub strings: *const StringHost,
    pub root: *mut *mut Menu,
    pub menu: *mut *mut Menu,
    pub modes: *mut i32,
    pub emenu: *mut i32,
    pub names_context: i32,
    pub menus_context: i32,
}
#[repr(C)]
pub struct CompletionCursor {
    pub menu: *mut Menu,
    pub advance: bool,
    pub buffer: [u8; 257],
}
fn white(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t')
}
/// # Safety
/// Arguments, context/pattern fields and completion state follow Native contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_set_context_in_menu_cmd(
    context: *mut i32,
    pattern: *mut *mut u8,
    command: *const u8,
    mut argument: *mut u8,
    force: bool,
    host: *const CompletionHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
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
        *h.emenu = i32::from(*command == b'e');
        if names && white(*p) {
            return ptr::null_mut();
        }
        if *p == 0 {
            let mut unmenu = false;
            *h.modes =
                super::reovim_get_menu_cmd_modes(command, force, ptr::null_mut(), &mut unmenu);
            if !unmenu {
                *h.modes = 127;
            }
            let mut menu = *h.root;
            let allocation = (*h.strings).allocation;
            let path = if after_dot != argument {
                reovim_xmemdupz(
                    argument.cast(),
                    after_dot.offset_from(argument) as usize - 1,
                    allocation,
                )
                .cast::<u8>()
            } else {
                ptr::null_mut()
            };
            let mut name = path;
            while !name.is_null() && *name != 0 {
                p = reovim_menu_name_skip(name, h.strings);
                while !menu.is_null() {
                    if super::reovim_menu_name_equal(
                        name,
                        (*menu).name,
                        (*menu).displayed,
                        (*menu).english,
                        (*menu).english_displayed,
                    ) {
                        if (*p != 0 && (*menu).children.is_null()) || (*menu).modes & *h.modes == 0
                        {
                            ((*allocation).free)(path.cast());
                            return ptr::null_mut();
                        }
                        break;
                    }
                    menu = (*menu).next;
                }
                if menu.is_null() {
                    ((*allocation).free)(path.cast());
                    return ptr::null_mut();
                }
                name = p;
                menu = (*menu).children;
            }
            ((*allocation).free)(path.cast());
            *context = if names {
                h.names_context
            } else {
                h.menus_context
            };
            *pattern = after_dot;
            *h.menu = menu;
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_menu_completion(
    index: i32,
    names_only: bool,
    cursor: *mut CompletionCursor,
    host: *const CompletionHost,
) -> *mut u8 {
    unsafe {
        let h = &*host;
        if index == 0 {
            (*cursor).menu = *h.menu;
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
                    || (*h.emenu != 0 && super::reovim_menu_is_separator(displayed))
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
        if (*menu).modes & *h.modes != 0 {
            text = if (*cursor).advance {
                (*menu).english_displayed
            } else {
                if (*menu).english_displayed.is_null() {
                    (*cursor).advance = true;
                }
                (*menu).displayed
            };
            if !names_only && !(*menu).children.is_null() {
                let buffer = ptr::addr_of_mut!((*cursor).buffer).cast::<u8>();
                unsafe extern "C" {
                    fn strnlen(text: *const core::ffi::c_char, max: usize) -> usize;
                }
                let end = strnlen(text.cast(), 255);
                ptr::copy_nonoverlapping(text, buffer, end);
                *buffer.add(end) = 1;
                *buffer.add(end + 1) = 0;
                text = buffer;
            }
        }
        if (*cursor).advance {
            (*cursor).menu = (*menu).next;
        }
        (*cursor).advance = !(*cursor).advance;
        text
    }
}
crate::foundations::layout!(
    reovim_menu_completion_host_layout,
    CompletionHost {
        strings,
        root,
        menu,
        modes,
        emenu,
        names_context,
        menus_context
    }
);
crate::foundations::layout!(
    reovim_menu_completion_cursor_layout,
    CompletionCursor {
        menu,
        advance,
        buffer
    }
);
