//! Retired `menu.c` (REOVIM_RUST_CORE): its errors, the functions of other modules it calls and the entry
//! points that others call.
#![allow(non_upper_case_globals, non_snake_case)]
use super::completion::reovim_get_menu_completion;
use super::execution::{reovim_get_menu_mode_flag, reovim_show_popupmenu};
use core::ffi::CStr;

pub(super) use reovim_command::command::normal::reovim_execute_normal_command as exec_normal_cmd;
pub(super) use reovim_command::command::normal::{restore_current_state, save_current_state};

pub(super) use crate::message::reovim_msg_outnum as msg_outnum;
pub(super) use crate::message::{emsg_cstr, msg_putchar};
pub(super) use crate::ui::retired::ui_call_update_menu;
pub(super) use crate::upcalls_l5_input::reovim_upcall_l5i_st_get_real_state as get_real_state;
pub(super) use reovim_expr::value::expression::evaluator::vars::delete_menu_translations as del_menutrans_vars;

/// `HLF_D` and `HLF_8` (highlight_defs.h).
pub(super) const HLF_D: i32 = 5;
pub(super) const HLF_8: i32 = 1;
/// `EVENT_MENUPOPUP` (auevents_enum.generated.h).
pub(super) const EVENT_MENUPOPUP: i32 = 83;
// `static` C callbacks of the retired file, ported one to one.
/// Errors of menu tree lookups and changes.
#[derive(Clone, Copy)]
pub(crate) enum MenuTreeError<'a> {
    /// E327
    NotSubmenu,
    /// E328
    OtherMode,
    /// E329, naming the missing path component.
    NoMenu(&'a [u8]),
    /// E330
    IsSubmenu,
    /// E331
    ItemInMenuBar,
    /// E332
    SeparatorInPath,
    /// E333
    NotItem,
    /// E334, naming the whole path.
    NotFound(&'a [u8]),
    /// E336
    PathNotSubmenu,
    /// E337
    NotFoundCheckNames,
    /// E792
    EmptyName,
    /// E1310
    Locked,
    /// E475, naming the menu path.
    InvalidPath(&'a [u8]),
    /// E488, naming the text behind the menu path.
    Trailing(&'a [u8]),
}
impl MenuTreeError<'_> {
    pub(crate) fn report(self) {
        let fixed = |text: &CStr| {
            crate::message::emsg_cstr(text);
        };
        let named = |format: &CStr, text: &[u8]| {
            let text = text.split(|&b| b == 0).next().unwrap_or_default();
            let text = std::ffi::CString::new(text).unwrap_or_default();
            crate::message::semsg_fmt(format, &[crate::message::FormatArg::Str(&text)]);
        };
        match self {
            Self::NotSubmenu => fixed(c"E327: Part of menu-item path is not sub-menu"),
            Self::OtherMode => fixed(reovim_base::errors::E_MENU_ONLY_EXISTS_IN_ANOTHER_MODE),
            Self::NoMenu(part) => named(c"E329: No menu \"%s\"", part),
            Self::IsSubmenu => fixed(c"E330: Menu path must not lead to a sub-menu"),
            Self::ItemInMenuBar => fixed(c"E331: Must not add menu items directly to menu bar"),
            Self::SeparatorInPath => fixed(c"E332: Separator cannot be part of a menu path"),
            Self::EmptyName => fixed(c"E792: Empty menu name"),
            Self::NotItem => fixed(c"E333: Menu path must lead to a menu item"),
            Self::NotFound(path) => named(c"E334: Menu not found: %s", path),
            Self::PathNotSubmenu => fixed(c"E336: Menu path must lead to a sub-menu"),
            Self::NotFoundCheckNames => fixed(c"E337: Menu not found - check menu names"),
            Self::InvalidPath(path) => named(reovim_base::errors::E_INVARG2, path),
            Self::Trailing(text) => named(reovim_base::errors::E_TRAILING_ARG, text),
            Self::Locked => fixed(reovim_base::errors::E_CANNOT_CHANGE_MENUS_WHILE_LISTING),
        }
    }
}
// C entry points of the retired file; each calls the Rust kernel with the tables above.

/// `char *get_menu_name(expand_T *xp, int idx)`
pub fn get_menu_name(
    _xp: &reovim_base::expand::Expand,
    idx: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    reovim_get_menu_completion(idx, true, take)
}
/// `char *get_menu_names(expand_T *xp, int idx)`
pub fn get_menu_names(
    _xp: &reovim_base::expand::Expand,
    idx: i32,
    take: &mut reovim_base::expand::TakeName<'_>,
) -> bool {
    reovim_get_menu_completion(idx, false, take)
}
/// `int get_menu_mode_flag(void)`
pub fn get_menu_mode_flag() -> i32 {
    reovim_get_menu_mode_flag(
        reovim_base::live_state::mode_state(),
        reovim_base::editor_globals::visual_active(),
        reovim_base::editor_globals::visual_select(),
        reovim_base::editor_globals::finish_op(),
    )
}
/// `void show_popupmenu(void)`
pub fn show_popupmenu() {
    reovim_show_popupmenu(
        reovim_base::live_state::mode_state(),
        reovim_base::editor_globals::visual_active(),
        reovim_base::editor_globals::visual_select(),
        reovim_base::editor_globals::finish_op(),
    );
}
