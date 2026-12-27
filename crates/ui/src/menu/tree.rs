//! Walks along menu paths. Errors are values here: the caller reports them when no level is borrowed.
use super::ownership::{Level, Menu, MenuPart, menu_path_parts, with_root_menus};
use super::retired::MenuTreeError;
use core::{cell::Cell, ffi::CStr};
use std::rc::Rc;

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

/// Whether the menus must not change now, with its error message.
pub(crate) fn refused_while_locked() -> bool {
    let locked = is_menus_locked();
    if locked {
        MenuTreeError::Locked.report();
    }
    locked
}
/// The first part of a menu path and the rest of it. A path that is used up names everything.
fn split_path(parts: &[Vec<u8>]) -> (&[u8], &[Vec<u8>]) {
    parts
        .split_first()
        .map_or((&[], &[]), |(part, rest)| (part, rest))
}
/// Enables or disables `modes` on the menus `parts` names in `level`. An empty part or one starting
/// with `*` names every menu of its level.
pub(crate) fn enable_menus<'a>(
    level: &Level,
    parts: &'a [Vec<u8>],
    modes: i32,
    enable: bool,
) -> Result<(), MenuTreeError<'a>> {
    if level.is_empty() {
        return Ok(());
    }
    let (part, rest) = split_path(parts);
    let named = if part.first().is_none_or(|&byte| byte == b'*') {
        level.menus()
    } else {
        vec![level.find(part).ok_or(MenuTreeError::NoMenu(part))?]
    };
    for menu in named {
        if !rest.is_empty() {
            if !menu.has_children() {
                return Err(MenuTreeError::NotSubmenu);
            }
            enable_menus(&menu.children, rest, modes, enable)?;
        } else if enable {
            menu.enabled.set(menu.enabled.get() | modes);
        } else {
            menu.enabled.set(menu.enabled.get() & !modes);
        }
    }
    Ok(())
}
/// Removes `modes` from the menus `parts` names in `level`, and those menus that have no mode left. An
/// empty part names every menu of its level.
pub(crate) fn remove_menus<'a>(
    level: &Level,
    parts: &'a [Vec<u8>],
    modes: i32,
) -> Result<(), MenuTreeError<'a>> {
    if level.is_empty() {
        return Ok(());
    }
    let (part, rest) = split_path(parts);
    if part.is_empty() {
        let mut result = Ok(());
        level.retain(|menu| {
            if result.is_ok() {
                result = remove_below(menu, rest, modes);
            }
            result.is_err() || remove_modes(menu, menu.modes.get() & !modes, modes)
        });
        return result;
    }
    let menu = level.find(part).ok_or(MenuTreeError::NoMenu(part))?;
    let used = menu.modes.get() & modes != 0;
    remove_below(&menu, rest, modes)?;
    if !used {
        return Err(MenuTreeError::OtherMode);
    }
    let below = menu.children.menus();
    let left = below.iter().fold(menu.modes.get() & !modes, |left, child| {
        left | child.modes.get()
    });
    if !remove_modes(&menu, left, modes) {
        level.remove(&menu);
    }
    Ok(())
}
/// Removes `modes` from the menus `rest` names below `menu`, when `menu` has one of them itself.
fn remove_below<'a>(menu: &Menu, rest: &'a [Vec<u8>], modes: i32) -> Result<(), MenuTreeError<'a>> {
    if !rest.is_empty() && !menu.has_children() {
        return Err(MenuTreeError::NotSubmenu);
    }
    if menu.modes.get() & modes == 0 {
        return Ok(());
    }
    remove_menus(&menu.children, rest, modes)
}
/// Leaves `menu` only the modes `left` after `modes` went. False when none is left but the tip.
fn remove_modes(menu: &Menu, left: i32, modes: i32) -> bool {
    menu.modes.set(left);
    if modes & 128 != 0 {
        menu.set_mapping(7, None);
    }
    left & 127 != 0
}
/// The menu `path` names, reporting E327, E328 or E329 when the walk fails. `path` is not empty.
pub(crate) fn find_menu(path: &[u8], modes: i32) -> Option<Rc<Menu>> {
    let parts = menu_path_parts(path);
    let found = walk(&parts, |menu, last| {
        if !last && !menu.has_children() {
            return Err(MenuTreeError::NotSubmenu);
        }
        if menu.modes.get() & modes == 0 {
            return Err(MenuTreeError::OtherMode);
        }
        Ok(())
    });
    match found {
        Ok(found) => found,
        Err(Stop::Missing(part)) => {
            MenuTreeError::NoMenu(part).report();
            None
        }
        Err(Stop::Refused(error)) => {
            error.report();
            None
        }
    }
}

/// Why a walk ended before the end of the path.
enum Stop<'a> {
    /// No menu has the name of this part.
    Missing(&'a [u8]),
    Refused(MenuTreeError<'a>),
}
/// The menu that `parts` leads to. `check` sees each menu on the way and whether it is the last. A
/// path without parts gives the first menu of the top.
fn walk(
    parts: &[Vec<u8>],
    check: impl Fn(&Menu, bool) -> Result<(), MenuTreeError<'static>>,
) -> Result<Option<Rc<Menu>>, Stop<'_>> {
    let mut found: Option<Rc<Menu>> = None;
    for (index, part) in parts.iter().enumerate() {
        let next = match &found {
            None => with_root_menus(|roots| roots.find(part)),
            Some(menu) => menu.children.find(part),
        };
        let menu = next.ok_or(Stop::Missing(part))?;
        check(&menu, index + 1 == parts.len()).map_err(Stop::Refused)?;
        found = Some(menu);
    }
    Ok(found.or_else(|| with_root_menus(Level::first)))
}

/// The menu item `path` names, for `:emenu` (E327, E333 or E334 when there is none).
pub(crate) fn menu_by_name(path: &CStr) -> Option<Rc<Menu>> {
    let parts = menu_path_parts(path.to_bytes());
    let found = walk(&parts, |menu, last| match (last, menu.has_children()) {
        (true, true) => Err(MenuTreeError::NotItem),
        (false, false) => Err(MenuTreeError::NotSubmenu),
        _ => Ok(()),
    });
    match found {
        Ok(Some(menu)) => return Some(menu),
        Err(Stop::Refused(error @ MenuTreeError::NotItem)) => {
            error.report();
            return None;
        }
        Err(Stop::Refused(error)) => error.report(),
        Ok(None) | Err(Stop::Missing(_)) => {}
    }
    MenuTreeError::NotFound(path.to_bytes()).report();
    None
}

/// The submenu `path` names, for the popup menu (E327, E336 or E337 when there is none).
pub(crate) fn submenu_by_name(path: &CStr) -> Option<Rc<Menu>> {
    let parts = menu_path_parts(path.to_bytes());
    let found = walk(&parts, |menu, last| match (menu.has_children(), last) {
        (true, _) => Ok(()),
        (false, true) => Err(MenuTreeError::PathNotSubmenu),
        (false, false) => Err(MenuTreeError::NotSubmenu),
    });
    match found {
        Ok(Some(menu)) => return Some(menu),
        Err(Stop::Refused(error)) => error.report(),
        Ok(None) | Err(Stop::Missing(_)) => MenuTreeError::NotFoundCheckNames.report(),
    }
    None
}
