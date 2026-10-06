//! Menu listing retains Native message services and interruption order.
use super::ownership::Menu;
use super::tree::{TreeHost, reovim_find_menu};
use core::ptr;
#[repr(C)]
pub struct DisplayHost {
    pub tree: *const TreeHost,
    pub interrupted: *const bool,
    pub character: unsafe extern "C-unwind" fn(i32),
    pub text: unsafe extern "C-unwind" fn(*const u8),
    pub number: unsafe extern "C-unwind" fn(i32),
    pub title: unsafe extern "C-unwind" fn(),
    pub name: unsafe extern "C-unwind" fn(*const u8),
    pub nop: unsafe extern "C-unwind" fn(),
    pub mapping: unsafe extern "C-unwind" fn(*const u8),
}
/// # Safety
/// Live menu graph and Native message services obey show_menus_recursive's
/// locking, single-thread and callback lifetime contracts.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_show_menus_recursive(
    mut menu: *mut Menu,
    modes: i32,
    mut depth: i32,
    host: *const DisplayHost,
) {
    unsafe {
        let h = &*host;
        if !menu.is_null() && (*menu).modes & modes == 0 {
            return;
        }
        if !menu.is_null() {
            (h.character)(i32::from(b'\n'));
            if *h.interrupted {
                return;
            }
            for _ in 0..depth {
                (h.text)(c"  ".as_ptr().cast());
            }
            if (*menu).priority != 0 {
                (h.number)((*menu).priority);
                (h.text)(c" ".as_ptr().cast());
            }
            (h.name)((*menu).name);
        }
        if !menu.is_null() && (*menu).children.is_null() {
            let mut next = 0;
            while next < 8 {
                let remaining = ((*menu).modes & modes) as u32 & 255 & (u32::MAX << next);
                if remaining == 0 {
                    break;
                }
                let bit = remaining.trailing_zeros() as usize;
                next = bit + 1;
                (h.character)(i32::from(b'\n'));
                if *h.interrupted {
                    return;
                }
                for _ in 0..depth + 2 {
                    (h.text)(c"  ".as_ptr().cast());
                }
                (h.text)(*(*(*h.tree).strings).mode_chars.add(bit));
                (h.character)(i32::from(if (*menu).noremap[bit] == -1 {
                    b'*'
                } else if (*menu).noremap[bit] == -2 {
                    b'&'
                } else {
                    b' '
                }));
                (h.character)(i32::from(if (*menu).silent[bit] { b's' } else { b' ' }));
                (h.character)(i32::from(
                    if (*menu).modes & (*menu).enabled & (1 << bit) == 0 {
                        b'-'
                    } else {
                        b' '
                    },
                ));
                (h.text)(c" ".as_ptr().cast());
                if *(*menu).strings[bit] == 0 {
                    (h.nop)();
                } else {
                    (h.mapping)((*menu).strings[bit]);
                }
            }
        } else {
            if menu.is_null() {
                menu = *(*h.tree).root;
                depth -= 1;
            } else {
                menu = (*menu).children;
            }
            while !menu.is_null() && !*h.interrupted {
                if !super::reovim_menu_is_hidden((*menu).displayed) {
                    reovim_show_menus_recursive(menu, modes, depth + 1, host);
                }
                menu = (*menu).next;
            }
        }
    }
}
/// # Safety
/// Path and Native tree/message services follow show_menus's original contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_show_menus(
    path: *mut u8,
    modes: i32,
    host: *const DisplayHost,
) -> i32 {
    unsafe {
        let h = &*host;
        let mut menu = ptr::null_mut();
        if *path != 0 {
            menu = reovim_find_menu(*(*h.tree).root, path, modes, h.tree);
            if menu.is_null() {
                return 0;
            }
        }
        *(*h.tree).locked += 1;
        (h.title)();
        reovim_show_menus_recursive(menu, modes, 0, host);
        *(*h.tree).locked -= 1;
        1
    }
}
crate::foundations::layout!(
    reovim_menu_display_host_layout,
    DisplayHost {
        tree,
        interrupted,
        character,
        text,
        number,
        title,
        name,
        nop,
        mapping
    }
);
