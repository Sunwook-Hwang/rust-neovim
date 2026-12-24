//! Menu tree navigation and recursive mode changes keep Native error services.
use super::ownership::{
    Menu, MenuPart, Siblings, SiblingsMut, menu_path_parts, named, reovim_free_menu,
    reovim_free_menu_string, with_root_menus,
};
use super::retired::MenuTreeError;
use core::{cell::Cell, ffi::CStr, ptr};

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
pub(crate) fn reovim_is_menus_locked() -> i32 {
    if is_menus_locked() {
        MenuTreeError::Locked.report();
        1
    } else {
        0
    }
}
/// Enables or disables `modes` on the menus `parts` names in the sibling list starting at
/// `first`. An empty part or one starting with `*` names every menu of its level.
pub(crate) fn menu_enable_recurse(
    first: Option<&mut Menu>,
    parts: &[Vec<u8>],
    modes: i32,
    enable: bool,
) -> bool {
    let Some(first) = first else {
        return true;
    };
    let (part, rest) = parts
        .split_first()
        .map_or((&[][..], &[][..]), |(part, rest)| (part.as_slice(), rest));
    let wanted = MenuPart::new(part);
    let every = part.first().is_none_or(|&byte| byte == b'*');
    for menu in SiblingsMut::from_first(Some(first)) {
        if !every && !menu.matches(&wanted) {
            continue;
        }
        if !rest.is_empty() {
            if !menu.has_children() {
                MenuTreeError::NotSubmenu.report();
                return false;
            }
            if !menu_enable_recurse(menu.children_mut().next(), rest, modes, enable) {
                return false;
            }
        } else if enable {
            menu.enabled |= modes;
        } else {
            menu.enabled &= !modes;
        }
        if !every {
            return true;
        }
    }
    if !every {
        MenuTreeError::NoMenu(part).report();
        return false;
    }
    true
}
/// # Safety
/// Link points into a live owned Native tree.
pub(crate) unsafe fn reovim_remove_menu(
    mut link: *mut *mut Menu,
    parts: &[Vec<u8>],
    modes: i32,
    silent: bool,
) -> i32 {
    let (part, rest) = parts
        .split_first()
        .map_or((&[][..], &[][..]), |(part, rest)| (part.as_slice(), rest));
    let wanted = MenuPart::new(part);
    unsafe {
        if (*link).is_null() {
            return 1;
        }
        let mut menu;
        loop {
            menu = *link;
            if menu.is_null() {
                break;
            }
            if part.is_empty() || (*menu).matches(&wanted) {
                if !rest.is_empty() && (*menu).children.is_null() {
                    if !silent {
                        MenuTreeError::NotSubmenu.report();
                    }
                    return 0;
                }
                if (*menu).modes & modes != 0 {
                    if reovim_remove_menu(ptr::addr_of_mut!((*menu).children), rest, modes, silent)
                        == 0
                    {
                        return 0;
                    }
                } else if !part.is_empty() {
                    if !silent {
                        MenuTreeError::OtherMode.report();
                    }
                    return 0;
                }
                if !part.is_empty() {
                    break;
                }
                (*menu).modes &= !modes;
                if modes & 128 != 0 {
                    reovim_free_menu_string(&mut *menu, 7);
                }
                if (*menu).modes & 127 == 0 {
                    reovim_free_menu(&mut *link);
                } else {
                    link = ptr::addr_of_mut!((*menu).next);
                }
            } else {
                link = ptr::addr_of_mut!((*menu).next);
            }
        }
        if !part.is_empty() {
            if menu.is_null() {
                if !silent {
                    MenuTreeError::NoMenu(part).report();
                }
                return 0;
            }
            (*menu).modes = (*menu)
                .children()
                .fold((*menu).modes & !modes, |acc, child| acc | child.modes);
            if modes & 128 != 0 {
                reovim_free_menu_string(&mut *menu, 7);
            }
            if (*menu).modes & 127 == 0 {
                *link = menu;
                reovim_free_menu(&mut *link);
            }
        }
        1
    }
}
/// The menu `path` names below the sibling list starting at `first`, reporting E327, E328 or
/// E329 when the walk fails.
pub(crate) fn reovim_find_menu<'a>(
    first: Option<&'a Menu>,
    path: &CStr,
    modes: i32,
) -> Option<&'a Menu> {
    debug_assert!(!path.to_bytes().is_empty());
    let parts = menu_path_parts(path.to_bytes());
    let mut menu = first;
    for (index, part) in parts.iter().enumerate() {
        let last = index + 1 == parts.len();
        let Some(found) = Siblings::from_first(menu).find(named(part)) else {
            MenuTreeError::NoMenu(part).report();
            return None;
        };
        if !last && !found.has_children() {
            MenuTreeError::NotSubmenu.report();
            return None;
        }
        if found.modes & modes == 0 {
            MenuTreeError::OtherMode.report();
            return None;
        }
        if last {
            return Some(found);
        }
        menu = found.first_child();
    }
    menu
}

fn as_raw(menu: &Menu) -> *mut Menu {
    ptr::from_ref(menu).cast_mut()
}

/// The menu item `path` names, for `:emenu` (E327, E333 or E334 when there is none).
pub(crate) fn reovim_menu_getbyname(path: &CStr) -> *mut Menu {
    let parts = menu_path_parts(path.to_bytes());
    let found = with_root_menus(|mut roots| {
        let mut menu = roots.next();
        for (index, part) in parts.iter().enumerate() {
            let last = index + 1 == parts.len();
            let Some(found) = Siblings::from_first(menu).find(named(part)) else {
                return Ok(None);
            };
            if last && found.has_children() {
                MenuTreeError::NotItem.report();
                return Err(());
            }
            if !last && !found.has_children() {
                MenuTreeError::NotSubmenu.report();
                return Ok(None);
            }
            if last {
                return Ok(Some(as_raw(found)));
            }
            menu = found.first_child();
        }
        Ok(menu.map(as_raw))
    });
    match found {
        Ok(Some(menu)) => menu,
        Ok(None) => {
            MenuTreeError::NotFound(path.to_bytes()).report();
            ptr::null_mut()
        }
        Err(()) => ptr::null_mut(),
    }
}

/// The submenu `path` names, for the popup menu (E327, E336 or E337 when there is none).
pub fn reovim_menu_find(path: &CStr) -> *mut Menu {
    let parts = menu_path_parts(path.to_bytes());
    let found = with_root_menus(|mut roots| {
        let mut menu = roots.next();
        for (index, part) in parts.iter().enumerate() {
            let last = index + 1 == parts.len();
            let Some(found) = Siblings::from_first(menu).find(named(part)) else {
                return Ok(None);
            };
            if !found.has_children() {
                if last {
                    MenuTreeError::PathNotSubmenu.report();
                } else {
                    MenuTreeError::NotSubmenu.report();
                }
                return Err(());
            }
            if last {
                return Ok(Some(as_raw(found)));
            }
            menu = found.first_child();
        }
        Ok(menu.map(as_raw))
    });
    match found {
        Ok(Some(menu)) => menu,
        Ok(None) => {
            MenuTreeError::NotFoundCheckNames.report();
            ptr::null_mut()
        }
        Err(()) => ptr::null_mut(),
    }
}
