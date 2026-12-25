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
                crate::message::msg_puts_bytes(b"  ");
            }
            if (*menu).priority != 0 {
                retired::msg_outnum((*menu).priority);
                crate::message::msg_puts_bytes(b" ");
            }
            crate::message::msg_outtrans_bytes(
                core::ffi::CStr::from_ptr((*menu).name.cast()).to_bytes(),
                retired::HLF_D,
                false,
            );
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
                    crate::message::msg_puts_bytes(b"  ");
                }
                crate::message::msg_puts_bytes(
                    core::ffi::CStr::from_ptr(
                        (*(&raw const retired::menu_mode_chars)
                            .cast::<*const u8>()
                            .add(bit))
                        .cast(),
                    )
                    .to_bytes(),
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
                crate::message::msg_puts_bytes(b" ");
                if *(*menu).strings[bit] == 0 {
                    crate::message::msg_puts_hl_bytes(b"<Nop>", retired::HLF_8, false);
                } else {
                    crate::message::msg_outtrans_special_bytes(
                        core::ffi::CStr::from_ptr((*menu).strings[bit].cast()).to_bytes(),
                        false,
                        0,
                    );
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
        crate::message::msg_puts_title_bytes(b"\n--- Menus ---");
        reovim_show_menus_recursive(menu, modes, 0);
        1
    })
}
