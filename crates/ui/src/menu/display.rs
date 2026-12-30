//! Menu listing retains Native message services and interruption order.
use super::ownership::{Level, Menu, with_root_menus};
use super::retired;
use super::tree::find_menu;

fn show_menus_below(menu: Option<&Menu>, modes: i32, depth: i32) {
    if let Some(menu) = menu {
        if menu.modes.get() & modes == 0 {
            return;
        }
        retired::msg_putchar(i32::from(b'\n'));
        if reovim_base::editor_globals::got_int() {
            return;
        }
        for _ in 0..depth {
            crate::message::msg_puts_bytes(b"  ");
        }
        if menu.priority != 0 {
            retired::msg_outnum(menu.priority);
            crate::message::msg_puts_bytes(b" ");
        }
        crate::message::msg_outtrans_bytes(menu.name_bytes(), retired::HLF_D, false);
    }
    if let Some(menu) = menu
        && !menu.has_children()
    {
        let mut next = 0;
        while next < 8 {
            let remaining = (menu.modes.get() & modes) as u32 & 255 & (u32::MAX << next);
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
            crate::message::msg_puts_bytes(super::MENU_MODE_NAMES[bit].to_bytes());
            let mapping = menu.mapping(bit);
            let mapping = mapping.as_ref();
            let noremap = mapping.map_or(0, |mapping| mapping.noremap);
            let silent = mapping.is_some_and(|mapping| mapping.silent);
            retired::msg_putchar(i32::from(if noremap == -1 {
                b'*'
            } else if noremap == -2 {
                b'&'
            } else {
                b' '
            }));
            retired::msg_putchar(i32::from(if silent { b's' } else { b' ' }));
            retired::msg_putchar(i32::from(
                if menu.modes.get() & menu.enabled.get() & (1 << bit) == 0 {
                    b'-'
                } else {
                    b' '
                },
            ));
            crate::message::msg_puts_bytes(b" ");
            let rhs = mapping.map_or(&[][..], |mapping| &mapping.keys);
            if rhs.is_empty() {
                crate::message::msg_puts_hl_bytes(b"<Nop>", retired::HLF_8, false);
            } else {
                crate::message::msg_outtrans_special_bytes(rhs, false, 0);
            }
        }
    } else {
        let (children, depth) = match menu {
            Some(menu) => (menu.children.menus(), depth),
            None => (with_root_menus(Level::menus), depth - 1),
        };
        for child in children {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            if !super::menu_is_hidden_bytes(child.displayed().to_bytes()) {
                show_menus_below(Some(&child), modes, depth + 1);
            }
        }
    }
}

pub(crate) fn show_menus(path: &[u8], modes: i32) {
    let menu = if path.is_empty() {
        None
    } else {
        let Some(menu) = find_menu(path, modes) else {
            return;
        };
        Some(menu)
    };
    let _lock = super::tree::MenuLockGuard::enter();
    crate::message::msg_puts_title_bytes(b"\n--- Menus ---");
    show_menus_below(menu.as_deref(), modes, 0);
}
