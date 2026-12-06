//! Menu listing retains Native message services and interruption order.
use super::ownership::Menu;
use super::retired;
use super::tree::reovim_find_menu;
use core::ptr;
/// # Safety
/// Live menu graph and Native message services obey show_menus_recursive's
/// locking, single-thread and callback lifetime contracts.
pub(crate) unsafe fn reovim_show_menus_recursive(mut menu: *mut Menu, modes: i32, mut depth: i32) {
    unsafe {
        if !menu.is_null() && (*menu).modes & modes == 0 {
            return;
        }
        if !menu.is_null() {
            retired::msg_putchar(i32::from(b'\n'));
            if *crate::startup::globals_retired::got_int
                .get()
                .cast_const()
                .cast::<bool>()
            {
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
                if *crate::startup::globals_retired::got_int
                    .get()
                    .cast_const()
                    .cast::<bool>()
                {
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
            if menu.is_null() {
                menu = *crate::startup::globals_retired::root_menu
                    .get()
                    .cast_const()
                    .cast::<*mut Menu>();
                depth -= 1;
            } else {
                menu = (*menu).children;
            }
            while !menu.is_null()
                && !*crate::startup::globals_retired::got_int
                    .get()
                    .cast_const()
                    .cast::<bool>()
            {
                if !super::reovim_menu_is_hidden((*menu).displayed) {
                    reovim_show_menus_recursive(menu, modes, depth + 1);
                }
                menu = (*menu).next;
            }
        }
    }
}
/// # Safety
/// Path and Native tree/message services follow show_menus's original contract.
pub(crate) unsafe fn reovim_show_menus(path: *mut u8, modes: i32) -> i32 {
    unsafe {
        let mut menu = ptr::null_mut();
        if *path != 0 {
            menu = reovim_find_menu(
                *crate::startup::globals_retired::root_menu
                    .get()
                    .cast_const()
                    .cast::<*mut Menu>(),
                path,
                modes,
            );
            if menu.is_null() {
                return 0;
            }
        }
        *retired::menus_locked.get() += 1;
        retired::msg_puts_title(retired::s(c"\n--- Menus ---"));
        reovim_show_menus_recursive(menu, modes, 0);
        *retired::menus_locked.get() -= 1;
        1
    }
}
