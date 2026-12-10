//! Menu listing retains Native message services and interruption order.
use super::ownership::{Menu, Siblings, with_root_menus};
use super::retired;
use super::tree::reovim_find_menu;
use core::{ffi::CStr, ptr};

pub(crate) fn reovim_show_menus_recursive(menu: Option<&Menu>, modes: i32, depth: i32) {
    let menu: *const Menu = menu.map_or(ptr::null(), core::ptr::from_ref);
    // SAFETY: `menu` traverses live main-thread `Menu` nodes; message helpers run on the main thread.
    unsafe {
        if !menu.is_null() && (*menu).modes & modes == 0 {
            return;
        }
        if !menu.is_null() {
            retired::msg_putchar(i32::from(b'\n'));
            if reovim_base::editor_globals::got_int() {
                return;
            }
            for _ in 0..depth {
                retired::msg_puts(c"  ".as_ptr().cast());
            }
            if (*menu).priority != 0 {
                retired::msg_outnum((*menu).priority);
                retired::msg_puts(c" ".as_ptr().cast());
            }
            let _ = retired::msg_outtrans((*menu).name, retired::HLF_D, false);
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
                retired::msg_putchar(i32::from(b'\n'));
                if reovim_base::editor_globals::got_int() {
                    return;
                }
                for _ in 0..depth + 2 {
                    retired::msg_puts(c"  ".as_ptr().cast());
                }
                retired::msg_puts(
                    *(&raw const retired::menu_mode_chars)
                        .cast::<*const u8>()
                        .add(bit),
                );
                retired::msg_putchar(i32::from(if (*menu).noremap[bit] == -1 {
                    b'*'
                } else if (*menu).noremap[bit] == -2 {
                    b'&'
                } else {
                    b' '
                }));
                retired::msg_putchar(i32::from(if (*menu).silent[bit] { b's' } else { b' ' }));
                retired::msg_putchar(i32::from(
                    if (*menu).modes & (*menu).enabled & (1 << bit) == 0 {
                        b'-'
                    } else {
                        b' '
                    },
                ));
                retired::msg_puts(c" ".as_ptr().cast());
                if *(*menu).strings[bit] == 0 {
                    retired::msg_puts_hl(retired::s(c"<Nop>"), retired::HLF_8, false);
                } else {
                    let _ = retired::msg_outtrans_special((*menu).strings[bit], false, 0);
                }
            }
        } else {
            let list = |children: Siblings<'_>, depth: i32| {
                for child in children {
                    if reovim_base::editor_globals::got_int() {
                        break;
                    }
                    let displayed = child.displayed_cstr().map_or(&[][..], CStr::to_bytes);
                    if !super::menu_is_hidden_bytes(displayed) {
                        reovim_show_menus_recursive(Some(child), modes, depth + 1);
                    }
                }
            };
            match menu.as_ref() {
                Some(menu) => list(menu.children(), depth),
                None => with_root_menus(|roots| list(roots, depth - 1)),
            }
        }
    }
}

pub(crate) fn reovim_show_menus(path: &CStr, modes: i32) -> i32 {
    with_root_menus(|mut roots| {
        let menu = if path.to_bytes().is_empty() {
            None
        } else {
            let Some(menu) = reovim_find_menu(roots.next(), path, modes) else {
                return 0;
            };
            Some(menu)
        };
        let _lock = super::tree::MenuLockGuard::enter();
        // SAFETY: Main-thread message output.
        unsafe { retired::msg_puts_title(retired::s(c"\n--- Menus ---")) };
        reovim_show_menus_recursive(menu, modes, 0);
        1
    })
}
