//! Menu tree navigation and recursive mode changes keep Native error services.
use super::ownership::{Menu, reovim_free_menu, reovim_free_menu_string, reovim_menu_name_skip};
use super::registry::equal;
use super::retired;
use crate::allocation::reovim_xstrdup;
use core::{cell::Cell, ptr};

std::thread_local! {
    static MENU_LOCK_DEPTH: Cell<i32> = const { Cell::new(0) };
}

/// Unwind-safe RAII guard for `menus_locked`.
pub(crate) struct MenuLockGuard;

impl MenuLockGuard {
    pub(crate) fn enter() -> Self {
        MENU_LOCK_DEPTH.with(|d| d.set(d.get() + 1));
        Self
    }
}

impl Drop for MenuLockGuard {
    fn drop(&mut self) {
        MENU_LOCK_DEPTH.with(|d| d.set(d.get() - 1));
    }
}

pub(crate) fn is_menus_locked() -> bool {
    MENU_LOCK_DEPTH.with(|d| d.get() > 0)
}

/// # Safety
/// Host carries the Native menu error service.
pub(crate) unsafe fn reovim_is_menus_locked() -> i32 {
    if is_menus_locked() {
        // SAFETY: Caller invokes on the editor thread where error reporting is valid.
        unsafe { retired::reovim_menu_native_tree_error(7, ptr::null()) };
        1
    } else {
        0
    }
}
/// # Safety
/// Menu is a live Native tree; mutable path and host obey original enable contract.
pub(crate) unsafe fn reovim_menu_enable_recurse(
    mut menu: *mut Menu,
    name: *mut u8,
    modes: i32,
    enable: i32,
) -> i32 {
    unsafe {
        if menu.is_null() {
            return 1;
        }
        let next = reovim_menu_name_skip(name);
        while !menu.is_null() {
            if *name == 0 || *name == b'*' || equal(name, menu) {
                if *next != 0 {
                    if (*menu).children.is_null() {
                        retired::reovim_menu_native_tree_error(0, ptr::null());
                        return 0;
                    }
                    if reovim_menu_enable_recurse((*menu).children, next, modes, enable) == 0 {
                        return 0;
                    }
                } else if enable != 0 {
                    (*menu).enabled |= modes;
                } else {
                    (*menu).enabled &= !modes;
                }
                if *name != 0 && *name != b'*' {
                    break;
                }
            }
            menu = (*menu).next;
        }
        if *name != 0 && *name != b'*' && menu.is_null() {
            retired::reovim_menu_native_tree_error(2, name);
            return 0;
        }
        1
    }
}
/// # Safety
/// Link points into a live owned Native tree and mutable path follows remove_menu's contract.
pub(crate) unsafe fn reovim_remove_menu(
    mut link: *mut *mut Menu,
    name: *mut u8,
    modes: i32,
    silent: bool,
) -> i32 {
    unsafe {
        if (*link).is_null() {
            return 1;
        }
        let next = reovim_menu_name_skip(name);
        let mut menu;
        loop {
            menu = *link;
            if menu.is_null() {
                break;
            }
            if *name == 0 || equal(name, menu) {
                if *next != 0 && (*menu).children.is_null() {
                    if !silent {
                        retired::reovim_menu_native_tree_error(0, ptr::null());
                    }
                    return 0;
                }
                if (*menu).modes & modes != 0 {
                    if reovim_remove_menu(ptr::addr_of_mut!((*menu).children), next, modes, silent)
                        == 0
                    {
                        return 0;
                    }
                } else if *name != 0 {
                    if !silent {
                        retired::reovim_menu_native_tree_error(1, ptr::null());
                    }
                    return 0;
                }
                if *name != 0 {
                    break;
                }
                (*menu).modes &= !modes;
                if modes & 128 != 0 {
                    reovim_free_menu_string(menu, 7);
                }
                if (*menu).modes & 127 == 0 {
                    reovim_free_menu(link);
                } else {
                    link = ptr::addr_of_mut!((*menu).next);
                }
            } else {
                link = ptr::addr_of_mut!((*menu).next);
            }
        }
        if *name != 0 {
            if menu.is_null() {
                if !silent {
                    retired::reovim_menu_native_tree_error(2, name);
                }
                return 0;
            }
            let mut remaining_modes = (*menu).modes & !modes;
            let mut child = (*menu).children;
            while !child.is_null() {
                remaining_modes |= (*child).modes;
                child = (*child).next;
            }
            (*menu).modes = remaining_modes;
            if modes & 128 != 0 {
                reovim_free_menu_string(menu, 7);
            }
            if (*menu).modes & 127 == 0 {
                *link = menu;
                reovim_free_menu(link);
            }
        }
        1
    }
}
/// # Safety
/// Nonempty terminated path, starting menu and host obey original find_menu contract.
pub(crate) unsafe fn reovim_find_menu(
    mut menu: *mut Menu,
    path: *const u8,
    modes: i32,
) -> *mut Menu {
    unsafe {
        debug_assert!(*path != 0);
        let saved = reovim_xstrdup(path);
        let mut name = saved;
        'path: while *name != 0 {
            let next = reovim_menu_name_skip(name);
            while !menu.is_null() {
                if equal(name, menu) {
                    if *next != 0 && (*menu).children.is_null() {
                        retired::reovim_menu_native_tree_error(0, ptr::null());
                        menu = ptr::null_mut();
                        break 'path;
                    } else if (*menu).modes & modes == 0 {
                        retired::reovim_menu_native_tree_error(1, ptr::null());
                        menu = ptr::null_mut();
                        break 'path;
                    } else if *next == 0 {
                        break 'path;
                    }
                    break;
                }
                menu = (*menu).next;
            }
            if menu.is_null() {
                retired::reovim_menu_native_tree_error(2, name);
                break;
            }
            name = next;
            debug_assert!(*name != 0);
            menu = (*menu).children;
        }
        reovim_base::allocation::ops::free(saved.cast());
        menu
    }
}
/// # Safety
/// Path and Native tree follow menu_getbyname's leaf-only lookup contract.
pub(crate) unsafe fn reovim_menu_getbyname(path: *const u8) -> *mut Menu {
    unsafe {
        let saved = reovim_xstrdup(path);
        let mut menu = *crate::startup::globals_retired::root_menu
            .get()
            .cast_const()
            .cast::<*mut Menu>();
        let mut name = saved;
        let mut gave_error = false;
        while *name != 0 {
            let next = reovim_menu_name_skip(name);
            while !menu.is_null() {
                if equal(name, menu) {
                    if *next == 0 && !(*menu).children.is_null() {
                        retired::reovim_menu_native_tree_error(3, ptr::null());
                        gave_error = true;
                        menu = ptr::null_mut();
                    } else if *next != 0 && (*menu).children.is_null() {
                        retired::reovim_menu_native_tree_error(0, ptr::null());
                        menu = ptr::null_mut();
                    }
                    break;
                }
                menu = (*menu).next;
            }
            if menu.is_null() || *next == 0 {
                break;
            }
            menu = (*menu).children;
            name = next;
        }
        reovim_base::allocation::ops::free(saved.cast());
        if menu.is_null() && !gave_error {
            retired::reovim_menu_native_tree_error(4, path);
        }
        menu
    }
}
/// # Safety
/// Path and Native tree follow menu_find's submenu-only lookup contract.
pub unsafe fn reovim_menu_find(path: *const u8) -> *mut Menu {
    unsafe {
        let mut menu = *crate::startup::globals_retired::root_menu
            .get()
            .cast_const()
            .cast::<*mut Menu>();
        let saved = reovim_xstrdup(path);
        let mut name = saved;
        let mut path_error = false;
        'path: while *name != 0 {
            let next = reovim_menu_name_skip(name);
            while !menu.is_null() {
                if equal(name, menu) {
                    if (*menu).children.is_null() {
                        retired::reovim_menu_native_tree_error(
                            if *next == 0 { 5 } else { 0 },
                            ptr::null(),
                        );
                        menu = ptr::null_mut();
                        path_error = true;
                        break 'path;
                    }
                    if *next == 0 {
                        break 'path;
                    }
                    break;
                }
                menu = (*menu).next;
            }
            if menu.is_null() {
                break;
            }
            menu = (*menu).children;
            name = next;
        }
        if menu.is_null() && !path_error {
            retired::reovim_menu_native_tree_error(6, ptr::null());
        }
        reovim_base::allocation::ops::free(saved.cast());
        menu
    }
}
