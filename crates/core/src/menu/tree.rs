//! Menu tree navigation and recursive mode changes keep Native error services.
use super::ownership::{
    Menu, StringHost, reovim_free_menu, reovim_free_menu_string, reovim_menu_name_skip,
};
use crate::allocation::reovim_xstrdup;
use core::ptr;
#[repr(C)]
pub struct TreeHost {
    pub strings: *const StringHost,
    pub root: *mut *mut Menu,
    pub locked: *mut i32,
    pub error: unsafe extern "C-unwind" fn(i32, *const u8),
}
unsafe fn equal(name: *const u8, menu: *const Menu) -> bool {
    unsafe {
        super::reovim_menu_name_equal(
            name,
            (*menu).name,
            (*menu).displayed,
            (*menu).english,
            (*menu).english_displayed,
        )
    }
}
/// # Safety
/// Host carries the current Native menu root link.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_get_root_menu(host: *const TreeHost) -> *mut *mut Menu {
    unsafe { (*host).root }
}
/// # Safety
/// Host carries the Native menu lock counter and error service.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_is_menus_locked(host: *const TreeHost) -> i32 {
    unsafe {
        let h = &*host;
        if *h.locked > 0 {
            (h.error)(7, ptr::null());
            1
        } else {
            0
        }
    }
}
/// # Safety
/// Menu is a live Native tree; mutable path and host obey original enable contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_menu_enable_recurse(
    mut menu: *mut Menu,
    name: *mut u8,
    modes: i32,
    enable: i32,
    host: *const TreeHost,
) -> i32 {
    unsafe {
        if menu.is_null() {
            return 1;
        }
        let h = &*host;
        let next = reovim_menu_name_skip(name, h.strings);
        while !menu.is_null() {
            if *name == 0 || *name == b'*' || equal(name, menu) {
                if *next != 0 {
                    if (*menu).children.is_null() {
                        (h.error)(0, ptr::null());
                        return 0;
                    }
                    if reovim_menu_enable_recurse((*menu).children, next, modes, enable, host) == 0
                    {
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
            (h.error)(2, name);
            return 0;
        }
        1
    }
}
/// # Safety
/// Link points into a live owned Native tree and mutable path follows remove_menu's contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_remove_menu(
    mut link: *mut *mut Menu,
    name: *mut u8,
    modes: i32,
    silent: bool,
    host: *const TreeHost,
) -> i32 {
    unsafe {
        if (*link).is_null() {
            return 1;
        }
        let h = &*host;
        let next = reovim_menu_name_skip(name, h.strings);
        let mut menu;
        loop {
            menu = *link;
            if menu.is_null() {
                break;
            }
            if *name == 0 || equal(name, menu) {
                if *next != 0 && (*menu).children.is_null() {
                    if !silent {
                        (h.error)(0, ptr::null());
                    }
                    return 0;
                }
                if (*menu).modes & modes != 0 {
                    if reovim_remove_menu(
                        ptr::addr_of_mut!((*menu).children),
                        next,
                        modes,
                        silent,
                        host,
                    ) == 0
                    {
                        return 0;
                    }
                } else if *name != 0 {
                    if !silent {
                        (h.error)(1, ptr::null());
                    }
                    return 0;
                }
                if *name != 0 {
                    break;
                }
                (*menu).modes &= !modes;
                if modes & 128 != 0 {
                    reovim_free_menu_string(menu, 7, h.strings);
                }
                if (*menu).modes & 127 == 0 {
                    reovim_free_menu(link, h.strings);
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
                    (h.error)(2, name);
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
                reovim_free_menu_string(menu, 7, h.strings);
            }
            if (*menu).modes & 127 == 0 {
                *link = menu;
                reovim_free_menu(link, h.strings);
            }
        }
        1
    }
}
/// # Safety
/// Nonempty terminated path, starting menu and host obey original find_menu contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_find_menu(
    mut menu: *mut Menu,
    path: *const u8,
    modes: i32,
    host: *const TreeHost,
) -> *mut Menu {
    unsafe {
        debug_assert!(*path != 0);
        let h = &*host;
        let allocation = (*h.strings).allocation;
        let saved = reovim_xstrdup(path, allocation);
        let mut name = saved;
        'path: while *name != 0 {
            let next = reovim_menu_name_skip(name, h.strings);
            while !menu.is_null() {
                if equal(name, menu) {
                    if *next != 0 && (*menu).children.is_null() {
                        (h.error)(0, ptr::null());
                        menu = ptr::null_mut();
                        break 'path;
                    } else if (*menu).modes & modes == 0 {
                        (h.error)(1, ptr::null());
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
                (h.error)(2, name);
                break;
            }
            name = next;
            debug_assert!(*name != 0);
            menu = (*menu).children;
        }
        ((*allocation).free)(saved.cast());
        menu
    }
}
/// # Safety
/// Path and Native tree follow menu_getbyname's leaf-only lookup contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_menu_getbyname(
    path: *const u8,
    host: *const TreeHost,
) -> *mut Menu {
    unsafe {
        let h = &*host;
        let allocation = (*h.strings).allocation;
        let saved = reovim_xstrdup(path, allocation);
        let mut menu = *h.root;
        let mut name = saved;
        let mut gave_error = false;
        while *name != 0 {
            let next = reovim_menu_name_skip(name, h.strings);
            while !menu.is_null() {
                if equal(name, menu) {
                    if *next == 0 && !(*menu).children.is_null() {
                        (h.error)(3, ptr::null());
                        gave_error = true;
                        menu = ptr::null_mut();
                    } else if *next != 0 && (*menu).children.is_null() {
                        (h.error)(0, ptr::null());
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
        ((*allocation).free)(saved.cast());
        if menu.is_null() && !gave_error {
            (h.error)(4, path);
        }
        menu
    }
}
/// # Safety
/// Path and Native tree follow menu_find's submenu-only lookup contract.
#[unsafe(no_mangle)]
pub unsafe extern "C-unwind" fn reovim_menu_find(
    path: *const u8,
    host: *const TreeHost,
) -> *mut Menu {
    unsafe {
        let h = &*host;
        let allocation = (*h.strings).allocation;
        let mut menu = *h.root;
        let saved = reovim_xstrdup(path, allocation);
        let mut name = saved;
        let mut path_error = false;
        'path: while *name != 0 {
            let next = reovim_menu_name_skip(name, h.strings);
            while !menu.is_null() {
                if equal(name, menu) {
                    if (*menu).children.is_null() {
                        (h.error)(if *next == 0 { 5 } else { 0 }, ptr::null());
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
            (h.error)(6, ptr::null());
        }
        ((*allocation).free)(saved.cast());
        menu
    }
}
crate::foundations::layout!(
    reovim_menu_tree_host_layout,
    TreeHost {
        strings,
        root,
        locked,
        error
    }
);
